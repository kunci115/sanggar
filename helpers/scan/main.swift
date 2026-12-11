import Foundation
import ModelIO
import RealityKit

// sanggar-scan INPUT_FOLDER OUT.usdz [preview|reduced|medium|full]
// Also writes OUT.obj beside it with its pictures (Texture_*.png), for tools that cannot read USD.
// Turns a folder of photographs taken around one object into a 3D model (Apple Object Capture).
let args = CommandLine.arguments
guard args.count >= 3 else { print("usage: objcap INPUT OUT.usdz [detail]"); exit(2) }
let input = URL(fileURLWithPath: args[1], isDirectory: true)
let output = URL(fileURLWithPath: args[2])
var detail = PhotogrammetrySession.Request.Detail.reduced
if args.count > 3 {
    switch args[3] {
    case "preview": detail = .preview
    case "medium": detail = .medium
    case "full": detail = .full
    default: detail = .reduced
    }
}
func exportObj() {
    let asset = MDLAsset(url: output)
    asset.loadTextures()
    let obj = output.deletingPathExtension().appendingPathExtension("obj")
    do { try asset.export(to: obj) } catch { print("obj export failed \(error)") }
}
do {
    let session = try PhotogrammetrySession(input: input, configuration: PhotogrammetrySession.Configuration())
    Task {
        do {
            for try await o in session.outputs {
                switch o {
                case .requestProgress(_, let f): print(String(format: "progress %.0f%%", f * 100)); fflush(stdout)
                case .requestComplete(_, let r): print("complete \(r)"); exportObj(); exit(0)
                case .requestError(_, let e): print("error \(e)"); exit(1)
                case .processingComplete: print("processing complete"); exit(0)
                case .inputComplete: print("input complete")
                case .invalidSample(let id, let why): print("invalid sample \(id) \(why)")
                case .skippedSample(let id): print("skipped \(id)")
                default: break
                }
            }
        } catch { print("failed \(error)"); exit(1) }
    }
    try session.process(requests: [.modelFile(url: output, detail: detail)])
    RunLoop.main.run()
} catch { print("could not start: \(error)"); exit(1) }
