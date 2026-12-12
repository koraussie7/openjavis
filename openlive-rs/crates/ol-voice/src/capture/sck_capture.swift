// system audio 캡처 헬퍼 (macOS 13+) — ScreenCaptureKit 루프백.
//
// 왜 별도 프로세스인가:
//  - ScreenCaptureKit 은 Swift/ObjC 전용이며 Rust 바인딩(objc2/screencapturekit-rs)은
//    macOS 버전별 API 차이가 커 유지보수가 어렵다. 검증된 얇은 Swift 실행 파일이 안전하다.
//  - 권한(TCC) 프롬프트가 이 프로세스에만 걸린다 — 서버 본체는 권한을 요구하지 않는다.
//
// 출력: stdout 으로 **raw PCM(16kHz mono f32 LE)** 을 계속 흘린다.
//       stderr 로 상태/에러 JSON 한 줄.
//
// 빌드: swiftc -O sck_capture.swift -o sck_capture
// 사용: ./sck_capture [sample_rate] [channel]
import ScreenCaptureKit
import AVFoundation
import Foundation

/// stderr 로 한 줄 JSON 을 남긴다(Rust 가 파싱).
func emit(_ obj: [String: Any]) {
    if let d = try? JSONSerialization.data(withJSONObject: obj),
       let s = String(data: d, encoding: .utf8) {
        FileHandle.standardError.write((s + "\n").data(using: .utf8)!)
    }
}

let args = CommandLine.arguments
let sampleRate = args.count > 1 ? (Int(args[1]) ?? 16000) : 16000
let channels = args.count > 2 ? (Int(args[2]) ?? 1) : 1

@available(macOS 13.0, *)
final class AudioSink: NSObject, SCStreamOutput, SCStreamDelegate {
    let out = FileHandle.standardOutput
    var totalSamples = 0
    var totalBytes = 0
    var peak: Float = 0

    func stream(_ s: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .audio, sb.isValid else { return }
        var ab: CMBlockBuffer?
        var abl = AudioBufferList()
        let st = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sb, bufferListSizeNeededOut: nil, bufferListOut: &abl,
            bufferListSize: MemoryLayout<AudioBufferList>.size,
            blockBufferAllocator: nil, blockBufferMemoryAllocator: nil,
            flags: 0, blockBufferOut: &ab)
        guard st == noErr else { return }
        let bufs = UnsafeMutableAudioBufferListPointer(&abl)
        for b in bufs {
            guard let d = b.mData else { continue }
            let n = Int(b.mDataByteSize) / MemoryLayout<Float>.size
            let p = d.bindMemory(to: Float.self, capacity: n)
            totalSamples += n
            totalBytes += Int(b.mDataByteSize)
            for i in 0..<n {
                let v = p[i]
                peak = max(peak, abs(v))
                var x = v
                out.write(Data(bytes: &x, count: 4))
            }
        }
    }

    func stream(_ s: SCStream, didStopWithError error: Error) {
        emit(["event": "stopped", "error": "\(error)"])
        exit(1)
    }
}

let sem = DispatchSemaphore(value: 0)
let sink = AudioSink()

Task {
    do {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
        guard let display = content.displays.first else {
            emit(["event": "error", "reason": "no_display"])
            sem.signal(); return
        }
        let filter = SCContentFilter(display: display, excludingWindows: [])
        let cfg = SCStreamConfiguration()
        cfg.capturesAudio = true
        cfg.excludesCurrentProcessAudio = true   // 우리 프로세스(TTS 재생) 소리는 제외
        cfg.sampleRate = Int(sampleRate)
        cfg.channelCount = Int(channels)
        // 비디오는 최소화 — 오디오만 필요하다(대역폭/배터리 절약).
        cfg.width = 2; cfg.height = 2
        cfg.minimumFrameInterval = CMTime(value: 1, timescale: 1)

        let stream = SCStream(filter: filter, configuration: cfg, delegate: sink)
        try stream.addStreamOutput(sink, type: .audio, sampleHandlerQueue: .global())
        try await stream.startCapture()
        emit(["event": "started", "sampleRate": Int(cfg.sampleRate), "channels": Int(cfg.channelCount)])
        // SIGPIPE/SIGTERM 으로 끝날 때까지 계속.
        while true { try await Task.sleep(nanoseconds: 60_000_000_000) }
    } catch {
        emit(["event": "error", "reason": "\(error)"])
        sem.signal()
    }
}
sem.wait()
