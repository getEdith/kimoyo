import AVFoundation
import Foundation

func read(_ path: String, expecting frames: Int) async -> Bool {
    let name = (path as NSString).lastPathComponent
    let asset = AVURLAsset(url: URL(fileURLWithPath: path))
    do {
        guard try await asset.load(.isPlayable) else {
            print("\(name): AVFoundation says it is not playable")
            return false
        }
        let reader = try AVAssetReader(asset: asset)
        var outputs: [(AVMediaType, AVAssetReaderTrackOutput)] = []
        for track in try await asset.load(.tracks) {
            let settings: [String: Any]
            switch track.mediaType {
            case .video:
                settings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange]
            case .audio:
                settings = [AVFormatIDKey: kAudioFormatLinearPCM]
            default:
                continue
            }
            let output = AVAssetReaderTrackOutput(track: track, outputSettings: settings)
            reader.add(output)
            outputs.append((track.mediaType, output))
        }
        guard reader.startReading() else {
            print("\(name): cannot start reading: \(reader.error?.localizedDescription ?? "unknown error")")
            return false
        }
        var pictures = 0
        var sound = 0
        for (kind, output) in outputs {
            while let buffer = output.copyNextSampleBuffer() {
                if kind == .video {
                    pictures += 1
                } else {
                    sound += CMSampleBufferGetNumSamples(buffer)
                }
            }
        }
        let complete = reader.status == .completed
        print("\(name): pictures \(pictures) of \(frames), sound samples \(sound), \(complete ? "read to the end" : "failed: \(reader.error?.localizedDescription ?? "unknown error")")")
        return complete && pictures == frames && sound > 0
    } catch {
        print("\(name): \(error.localizedDescription)")
        return false
    }
}

let arguments = Array(CommandLine.arguments.dropFirst())
let frames = Int(arguments.first ?? "") ?? 0
let paths = Array(arguments.dropFirst())
let finished = DispatchSemaphore(value: 0)
var passed = !paths.isEmpty
Task {
    for path in paths where !(await read(path, expecting: frames)) {
        passed = false
    }
    finished.signal()
}
finished.wait()
exit(passed ? 0 : 1)
