use super::{
    decode::{DecodeContext, DecodeFrame, Decoder},
    CodecInfo, Priority,
};
use crate::{
    common::{DataFormat, DATA_H264_720P, TEST_TIMEOUT_MS},
    ffmpeg::{AVHWDeviceType, AVPixelFormat},
};
use std::{sync::OnceLock, time::Instant};

pub(super) fn available_decoders() -> Vec<CodecInfo> {
    static CODECS: OnceLock<Vec<CodecInfo>> = OnceLock::new();
    CODECS.get_or_init(probe_decoders).clone()
}

fn probe_decoders() -> Vec<CodecInfo> {
    let mut result = Vec::new();
    if let Some(codec) = probe_h264() {
        result.push(codec);
    }
    let software = CodecInfo::soft();
    result.extend(software.h264);
    result.extend(software.h265);
    result
}

fn probe_h264() -> Option<CodecInfo> {
    let name = "h264_mediacodec";
    let mut decoder = match Decoder::new(DecodeContext {
        name: name.to_owned(),
        device_type: AVHWDeviceType::AV_HWDEVICE_TYPE_MEDIACODEC,
        thread_count: 1,
    }) {
        Ok(decoder) => decoder,
        Err(()) => {
            log::debug!("Android MediaCodec H264 probe could not create a decoder");
            return None;
        }
    };
    let start = Instant::now();
    // MediaCodec initialization is asynchronous: an accepted packet is not
    // proof of decoding support, and its first output can arrive on a later call.
    for _ in 0..8 {
        if start.elapsed().as_millis() >= TEST_TIMEOUT_MS as u128 {
            break;
        }
        match decoder.decode(DATA_H264_720P) {
            Ok(frames) if valid_probe_output(frames) => {
                log::info!(
                    "Android MediaCodec H264 probe passed: {} frame(s), 1280x720/{:?}",
                    frames.len(),
                    frames[0].pixfmt
                );
                return Some(CodecInfo {
                    name: name.to_owned(),
                    format: DataFormat::H264,
                    hwdevice: AVHWDeviceType::AV_HWDEVICE_TYPE_MEDIACODEC,
                    priority: Priority::Best as _,
                    ..Default::default()
                });
            }
            Ok(frames) if frames.is_empty() => {}
            Ok(_) => break,
            Err(error) => {
                log::debug!("Android MediaCodec H264 probe failed: {error}");
                break;
            }
        }
    }
    log::debug!("Android MediaCodec H264 probe produced no valid 720p frame");
    None
}

fn valid_probe_output(frames: &[DecodeFrame]) -> bool {
    !frames.is_empty()
        && frames.iter().all(|frame| {
            frame.width == 1280
                && frame.height == 720
                && matches!(
                    frame.pixfmt,
                    AVPixelFormat::AV_PIX_FMT_NV12 | AVPixelFormat::AV_PIX_FMT_YUV420P
                )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepted_packet_without_output_is_not_support() {
        assert!(!valid_probe_output(&[]));
    }

    #[test]
    fn probe_requires_valid_output_resolution() {
        let mut frame = DecodeFrame {
            width: 1280,
            height: 720,
            pixfmt: AVPixelFormat::AV_PIX_FMT_NV12,
            data: vec![],
            linesize: vec![],
            key: false,
        };
        assert!(valid_probe_output(std::slice::from_ref(&frame)));
        frame.pixfmt = AVPixelFormat::AV_PIX_FMT_YUV420P;
        assert!(valid_probe_output(std::slice::from_ref(&frame)));
        frame.width = 640;
        assert!(!valid_probe_output(&[frame]));
    }
}
