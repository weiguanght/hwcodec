use super::{
    decode::{DecodeContext, DecodeFrame, Decoder},
    CodecInfo, Priority,
};
use crate::{
    common::{DataFormat, DATA_H264_720P, DATA_H265_720P},
    ffmpeg::{AVHWDeviceType, AVPixelFormat},
};

#[link(name = "VideoToolbox", kind = "framework")]
extern "C" {
    // Boolean is an unsigned byte in the VideoToolbox C API (available since iOS 11).
    fn VTIsHardwareDecodeSupported(codec_type: u32) -> u8;
}

pub(super) fn available_decoders() -> Vec<CodecInfo> {
    let mut result = Vec::new();
    for (format, name, fourcc, data) in [
        (DataFormat::H264, "h264", *b"avc1", DATA_H264_720P),
        (DataFormat::H265, "hevc", *b"hvc1", DATA_H265_720P),
    ] {
        if let Some(codec) = probe(format, name, u32::from_be_bytes(fourcc), data) {
            result.push(codec);
        }
    }
    let software = CodecInfo::soft();
    result.extend(software.h264);
    result.extend(software.h265);
    result
}

fn probe(format: DataFormat, name: &str, fourcc: u32, data: &[u8]) -> Option<CodecInfo> {
    if unsafe { VTIsHardwareDecodeSupported(fourcc) } == 0 {
        log::debug!("iOS VideoToolbox reports no hardware support for {name}");
        return None;
    }
    let mut decoder = match Decoder::new(DecodeContext {
        name: name.to_owned(),
        device_type: AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX,
        thread_count: 1,
    }) {
        Ok(decoder) => decoder,
        Err(()) => {
            log::warn!("iOS VideoToolbox {name} probe could not create a FFmpeg hardware decoder");
            return None;
        }
    };
    let frames = match decoder.decode(data) {
        Ok(frames) => frames,
        Err(error) => {
            log::debug!("iOS VideoToolbox {name} probe decode failed: {error}");
            return None;
        }
    };
    // The FFmpeg hardware path also requires a hardware frame context before transfer.
    if !valid_probe_output(frames) {
        log::debug!("iOS VideoToolbox {name} probe produced no valid 720p NV12 frame");
        return None;
    }
    log::info!(
        "iOS VideoToolbox {name} probe passed: {} frame(s), 1280x720/NV12",
        frames.len()
    );
    Some(CodecInfo {
        name: name.to_owned(),
        format,
        hwdevice: AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX,
        priority: Priority::Best as _,
        ..Default::default()
    })
}

fn valid_probe_output(frames: &[DecodeFrame]) -> bool {
    !frames.is_empty()
        && frames.iter().all(|frame| {
            frame.width == 1280
                && frame.height == 720
                && frame.pixfmt == AVPixelFormat::AV_PIX_FMT_NV12
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_output_is_not_hardware_support() {
        assert!(!valid_probe_output(&[]));
    }

    #[test]
    fn invalid_output_is_not_hardware_support() {
        let frame = DecodeFrame {
            width: 640,
            height: 720,
            pixfmt: AVPixelFormat::AV_PIX_FMT_NV12,
            data: vec![],
            linesize: vec![],
            key: false,
        };
        assert!(!valid_probe_output(&[frame]));
    }

    #[test]
    fn hardware_candidate_requires_real_ffmpeg_output() {
        let codecs = available_decoders();
        let fourcc = u32::from_be_bytes(*b"avc1");
        if unsafe { VTIsHardwareDecodeSupported(fourcc) } != 0 {
            assert!(codecs.iter().any(|codec| codec.name == "h264"
                && codec.hwdevice == AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX));
        }
        assert!(codecs
            .iter()
            .any(|codec| codec.name == "h264"
                && codec.hwdevice == AVHWDeviceType::AV_HWDEVICE_TYPE_NONE));
    }
}
