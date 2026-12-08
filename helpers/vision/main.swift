// sanggar-vision cut <photo> <out.png>
//
// Lifts the product out of a photo with Apple's Vision framework, on this machine only.
// A separate program because the Rust workspace forbids `unsafe`, which calling Vision needs.
// Complexity: O(p) for p pixels, plus O(i p) to choose among i detected objects.
import CoreImage
import Foundation
import Vision

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

let args = CommandLine.arguments
guard args.count == 4, args[1] == "cut" else { fail("usage: sanggar-vision cut <photo> <out.png>") }

// Phone photos record their rotation; apply it before anything else.
guard let upright = CIImage(contentsOf: URL(fileURLWithPath: args[2]),
                            options: [.applyOrientationProperty: true])
else { fail("the photo cannot be read") }
if upright.extent.width * upright.extent.height > 48_000_000 { fail("the photo is too large") }

let handler = VNImageRequestHandler(ciImage: upright)
let request = VNGenerateForegroundInstanceMaskRequest()
do { try handler.perform([request]) } catch { fail("Vision failed: \(error.localizedDescription)") }
guard let found = request.results?.first, !found.allInstances.isEmpty
else { fail("no product stands out in this photo") }

// The product is the object covering most of the middle of the picture.
var best = IndexSet(integer: found.allInstances.first!)
var most = -1
for index in found.allInstances {
    guard let mask = try? found.generateScaledMaskForImage(forInstances: [index], from: handler)
    else { continue }
    CVPixelBufferLockBaseAddress(mask, .readOnly)
    let width = CVPixelBufferGetWidth(mask), height = CVPixelBufferGetHeight(mask)
    let row = CVPixelBufferGetBytesPerRow(mask) / 4
    let values = CVPixelBufferGetBaseAddress(mask)!.assumingMemoryBound(to: Float32.self)
    var count = 0
    for y in stride(from: height / 4, to: 3 * height / 4, by: 8) {
        for x in stride(from: width / 3, to: 2 * width / 3, by: 8) where values[y * row + x] > 0.5 {
            count += 1
        }
    }
    CVPixelBufferUnlockBaseAddress(mask, .readOnly)
    if count > most { most = count; best = [index] }
}

do {
    let buffer = try found.generateMaskedImage(
        ofInstances: best, from: handler, croppedToInstancesExtent: true)
    var cut = CIImage(cvPixelBuffer: buffer)
    // Larger than a frame can show only costs memory.
    let tallest: CGFloat = 2000
    if cut.extent.height > tallest {
        let scale = tallest / cut.extent.height
        cut = cut.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
    }
    try CIContext().writePNGRepresentation(
        of: cut, to: URL(fileURLWithPath: args[3]), format: .RGBA8,
        colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!)
} catch {
    fail("cutting failed: \(error.localizedDescription)")
}
