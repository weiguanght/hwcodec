#pragma once

#include <algorithm>
#include <chrono>
#include <cstdlib>
#include <cstdint>
#include <mutex>
#include <sstream>
#include <string>

class GpuQueryTiming {
public:
  bool success = false;

  GpuQueryTiming() : enabled_(enabled()) {
    if (enabled_)
      started_ = Clock::now();
  }

  ~GpuQueryTiming() {
    if (!enabled_)
      return;
    const auto us = std::chrono::duration_cast<std::chrono::microseconds>(
                        Clock::now() - started_).count();
    static std::mutex mutex;
    static auto since = Clock::now();
    static uint64_t frames = 0, total = 0, maximum = 0, failed = 0;
    std::string report;
    {
      std::lock_guard<std::mutex> lock(mutex);
      frames++;
      total += static_cast<uint64_t>(us);
      maximum = (std::max)(maximum, static_cast<uint64_t>(us));
      failed += !success;
      if (Clock::now() - since >= std::chrono::seconds(2)) {
        std::ostringstream out;
        out << "video_trace_gpu_query samples=" << frames
            << " avg_us=" << total / frames << " max_us=" << maximum
            << " failed=" << failed;
        report = out.str();
        frames = total = maximum = failed = 0;
        since = Clock::now();
      }
    }
    if (!report.empty())
      LOG_INFO(report);
  }

private:
  using Clock = std::chrono::steady_clock;
  bool enabled_;
  Clock::time_point started_;
  static bool enabled() {
    static const bool value = [] {
      const char *value = std::getenv("FASTDESK_VIDEO_TRACE");
      return value && std::string(value) == "1";
    }();
    return value;
  }
};
