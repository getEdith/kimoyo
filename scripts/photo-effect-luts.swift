import CoreGraphics
import CoreImage
import CoreImage.CIFilterBuiltins
import Foundation

func effect(_ name: String) -> (CIImage) -> CIImage {
    { image in
        let filter = CIFilter(name: name)!
        filter.setValue(image, forKey: kCIInputImageKey)
        return filter.outputImage!
    }
}

func sepia(_ intensity: Float) -> (CIImage) -> CIImage {
    { image in
        let filter = CIFilter.sepiaTone()
        filter.inputImage = image
        filter.intensity = intensity
        return filter.outputImage!
    }
}

func vivid(_ image: CIImage) -> CIImage {
    let controls = CIFilter.colorControls()
    controls.inputImage = image
    controls.saturation = 1.35
    controls.contrast = 1.08
    let vibrance = CIFilter.vibrance()
    vibrance.inputImage = controls.outputImage
    vibrance.amount = 0.4
    return vibrance.outputImage!
}

func temperature(_ warmth: Double, _ tint: Double) -> (CIImage) -> CIImage {
    { image in
        let filter = CIFilter.temperatureAndTint()
        filter.inputImage = image
        filter.neutral = CIVector(x: 6500, y: 0)
        filter.targetNeutral = CIVector(x: 6500 - warmth * 2600, y: tint * 60)
        return filter.outputImage!
    }
}

let looks: [(String, (CIImage) -> CIImage)] = [
    ("Mono", effect("CIPhotoEffectMono")),
    ("Noir", effect("CIPhotoEffectNoir")),
    ("Chrome", effect("CIPhotoEffectChrome")),
    ("Fade", effect("CIPhotoEffectFade")),
    ("Instant", effect("CIPhotoEffectInstant")),
    ("Process", effect("CIPhotoEffectProcess")),
    ("Tonal", effect("CIPhotoEffectTonal")),
    ("Transfer", effect("CIPhotoEffectTransfer")),
    ("Sepia", sepia(0.9)),
    ("Vivid", vivid),
    ("Vintage", { effect("CIPhotoEffectFade")(sepia(0.35)($0)) }),
]

let arguments = CommandLine.arguments
let output = arguments.count > 1 ? arguments[1] : "assets/image-edit/photo-effects.lut.z"
let size = arguments.count > 2 ? Int(arguments[2]) ?? 33 : 33

let sRGB = CGColorSpace(name: CGColorSpace.sRGB)!
let context = CIContext(options: [.workingColorSpace: sRGB, .cacheIntermediates: false])

func grid(_ size: Int) -> (CIImage, Int, Int) {
    let width = size * size
    let height = size
    var values = [Float]()
    values.reserveCapacity(width * height * 4)
    for b in 0..<size {
        for g in 0..<size {
            for r in 0..<size {
                values += [
                    Float(r) / Float(size - 1), Float(g) / Float(size - 1),
                    Float(b) / Float(size - 1), 1,
                ]
            }
        }
    }
    let data = values.withUnsafeBufferPointer { Data(buffer: $0) }
    let image = CIImage(
        bitmapData: data, bytesPerRow: width * 16, size: CGSize(width: width, height: height),
        format: .RGBAf, colorSpace: sRGB)
    return (image, width, height)
}

func renderFloat(_ image: CIImage, _ width: Int, _ height: Int) -> [Float] {
    var out = [Float](repeating: 0, count: width * height * 4)
    context.render(
        image, toBitmap: &out, rowBytes: width * 16,
        bounds: CGRect(x: 0, y: 0, width: width, height: height), format: .RGBAf, colorSpace: sRGB)
    return out
}

func render8(_ look: (CIImage) -> CIImage, _ rgb: [UInt8]) -> [UInt8] {
    var pixel = [rgb[0], rgb[1], rgb[2], 255]
    let provider = CGDataProvider(data: Data(pixel) as CFData)!
    let cg = CGImage(
        width: 1, height: 1, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: 4, space: sRGB,
        bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue),
        provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)!
    context.render(
        look(CIImage(cgImage: cg)), toBitmap: &pixel, rowBytes: 4,
        bounds: CGRect(x: 0, y: 0, width: 1, height: 1), format: .RGBA8, colorSpace: sRGB)
    return Array(pixel[0..<3])
}

func floatImage(_ values: [Float], _ width: Int, _ height: Int) -> CIImage {
    let data = values.withUnsafeBufferPointer { Data(buffer: $0) }
    return CIImage(
        bitmapData: data, bytesPerRow: width * 16, size: CGSize(width: width, height: height),
        format: .RGBAf, colorSpace: sRGB)
}

func appendCube(_ look: (CIImage) -> CIImage, _ cubeSize: Int, to blob: inout Data) {
    let (input, width, height) = grid(cubeSize)
    let values = renderFloat(look(input), width, height)
    var previous: [UInt8] = [0, 0, 0]
    for index in 0..<(width * height) {
        if index % cubeSize == 0 { previous = [0, 0, 0] }
        for channel in 0..<3 {
            let value = UInt8((min(max(values[index * 4 + channel], 0), 1) * 255).rounded())
            blob.append(value &- previous[channel])
            previous[channel] = value
        }
    }
}

func vibrance(_ amount: Double) -> (CIImage) -> CIImage {
    { image in
        let filter = CIFilter.vibrance()
        filter.inputImage = image
        filter.amount = Float(amount)
        return filter.outputImage!
    }
}

func highlightShadow(_ highlight: Double, _ shadow: Double) -> (CIImage) -> CIImage {
    { image in
        let filter = CIFilter.highlightShadowAdjust()
        filter.inputImage = image
        filter.highlightAmount = Float(highlight)
        filter.shadowAmount = Float(shadow)
        return filter.outputImage!
    }
}

func toneCurve(_ highlights: Double) -> (CIImage) -> CIImage {
    { image in
        let lift = highlights * 0.12
        let filter = CIFilter.toneCurve()
        filter.inputImage = image
        filter.point0 = CGPoint(x: 0, y: 0)
        filter.point1 = CGPoint(x: 0.25, y: 0.25)
        filter.point2 = CGPoint(x: 0.5, y: 0.5 + lift * 0.4)
        filter.point3 = CGPoint(x: 0.75, y: min(0.75 + lift, 0.98))
        filter.point4 = CGPoint(x: 1, y: 1)
        return filter.outputImage!
    }
}

var blob = Data("KLUT".utf8)
blob.append(UInt8(size))
blob.append(UInt8(looks.count))
for (_, look) in looks {
    appendCube(look, size, to: &blob)
}

let steps = 21
blob.append(UInt8(steps))
let primaries = floatImage([0.5, 0, 0, 1, 0, 0.5, 0, 1, 0, 0, 0.5, 1], 3, 1)
for tintIndex in 0..<steps {
    for warmthIndex in 0..<steps {
        let warmth = Double(warmthIndex) / Double(steps - 1) * 2 - 1
        let tint = Double(tintIndex) / Double(steps - 1) * 2 - 1
        let values = renderFloat(temperature(warmth, tint)(primaries), 3, 1)
        for row in 0..<3 {
            for column in 0..<3 {
                var bits = (values[column * 4 + row] * 2).bitPattern.littleEndian
                withUnsafeBytes(of: &bits) { blob.append(contentsOf: $0) }
            }
        }
    }
}

let curveSteps = 20
let curveSamples = 256
blob.append(UInt8(curveSteps))
var ramp = [Float]()
for index in 0..<curveSamples {
    let value = Float(index) / Float(curveSamples - 1)
    ramp += [value, value, value, 1]
}
let rampImage = floatImage(ramp, curveSamples, 1)
for step in 1...curveSteps {
    let values = renderFloat(toneCurve(Double(step) / Double(curveSteps))(rampImage), curveSamples, 1)
    for index in 0..<curveSamples {
        var bits = UInt16((min(max(values[index * 4], 0), 1) * 65535).rounded()).littleEndian
        withUnsafeBytes(of: &bits) { blob.append(contentsOf: $0) }
    }
}

let detail = 17
let vibranceAmounts = stride(from: -1.0, through: 1.0, by: 0.25).map { $0 }
blob.append(UInt8(detail))
blob.append(UInt8(vibranceAmounts.count))
for amount in vibranceAmounts {
    appendCube(vibrance(amount), detail, to: &blob)
}
let highlightAmounts = [0.2, 0.6, 1.0]
let shadowAmounts = stride(from: -1.0, through: 1.0, by: 0.5).map { $0 }
blob.append(UInt8(highlightAmounts.count))
blob.append(UInt8(shadowAmounts.count))
for highlight in highlightAmounts {
    for shadow in shadowAmounts {
        appendCube(highlightShadow(highlight, shadow), detail, to: &blob)
    }
}

let compressed = try (blob as NSData).compressed(using: .zlib) as Data
try compressed.write(to: URL(fileURLWithPath: output))
print("wrote \(output): \(blob.count) bytes raw, \(compressed.count) compressed")

let probes: [[UInt8]] = [[37, 201, 90], [250, 10, 128], [128, 128, 128], [12, 34, 56], [200, 180, 40]]
print("pub const REFERENCE: &[(Preset, [u8; 3], [u8; 3])] = &[")
for (name, look) in looks {
    for probe in probes {
        let out = render8(look, probe)
        print("    (Preset::\(name), \(probe), \(out.map { Int($0) })),")
    }
}
print("];")
