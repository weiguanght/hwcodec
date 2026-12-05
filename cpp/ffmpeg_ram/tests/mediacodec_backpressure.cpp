// Android device regression: pass a single Annex-B H264 keyframe as argv[1].
#include <cstdio>
#include <vector>
#include "../ffmpeg_ram_decode.cpp"

extern "C" void hwcodec_log(int, const char *message) { fprintf(stderr, "%s\n", message); }
extern "C" void hwcodec_av_log_callback(int, const char *message) { fprintf(stderr, "%s", message); }

struct Output { int frames = 0; };
void output(const void *obj, int w, int h, AVPixelFormat, int *, uint8_t **, int) {
  if (w != 3840 || h != 2160) std::abort();
  ((Output *)obj)->frames++;
}

int main(int argc, char **argv) {
  if (argc != 2) return 2;
  FILE *file = fopen(argv[1], "rb");
  if (!file) return 3;
  fseek(file, 0, SEEK_END);
  long size = ftell(file);
  rewind(file);
  std::vector<uint8_t> bytes(size + AV_INPUT_BUFFER_PADDING_SIZE, 0);
  if (fread(bytes.data(), 1, size, file) != (size_t)size) return 4;
  fclose(file);
  auto *decoder = ffmpeg_ram_new_decoder("h264_mediacodec", AV_HWDEVICE_TYPE_MEDIACODEC, 1, output);
  if (!decoder) return 5;
  Output result;
  if (ffmpeg_ram_decode(decoder, bytes.data(), size, &result) != 0) return 6;
  int accepted = 1;
  AVPacket packet = {};
  packet.data = bytes.data();
  packet.size = size;
  int ret = 0;
  for (int i = 0; i < 100; i++) {
    ret = avcodec_send_packet(decoder->c_, &packet);
    if (ret != 0) break;
    accepted++;
  }
  if (ret != AVERROR(EAGAIN)) return 7;
  // The production API must accept this packet after draining, not drop it or
  // report a fatal error. Feeding more frames also checks continued operation.
  for (int i = 0; i < 60; i++) {
    ret = ffmpeg_ram_decode(decoder, bytes.data(), size, &result);
    if (ret != 0) { fprintf(stderr, "decode failed: packet=%d ret=%d output=%d\n", i, ret, result.frames); return 8; }
    accepted++;
  }
  if (avcodec_send_packet(decoder->c_, nullptr) != 0) return 9;
  AVFrame *frame = av_frame_alloc();
  auto start = util::now();
  do {
    ret = avcodec_receive_frame(decoder->c_, frame);
    if (ret == 0) {
      output(&result, frame->width, frame->height, (AVPixelFormat)frame->format, frame->linesize, frame->data, 0);
      av_frame_unref(frame);
    } else if (ret == AVERROR(EAGAIN)) {
      av_usleep(1000);
    } else if (ret != AVERROR_EOF) return 10;
  } while (ret != AVERROR_EOF && util::elapsed_ms(start) < 1000);
  av_frame_free(&frame);
  ffmpeg_ram_free_decoder(decoder);
  printf("EAGAIN regression: accepted=%d output=%d drain=%d\n", accepted, result.frames, ret);
  return ret == AVERROR_EOF && result.frames == accepted ? 0 : 11;
}
