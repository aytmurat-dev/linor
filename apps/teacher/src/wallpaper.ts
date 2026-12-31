/** The limits of `linor_core::consts`. */
const DESKTOP = { side: 3840, bytes: 5 * 1024 * 1024, quality: 0.9 };

/** Draws the picture anew as a JPEG, so nothing else of the file leaves this computer (11.6). */
export async function toJpeg(file: Blob, limits = DESKTOP): Promise<Uint8Array> {
  const picture = await createImageBitmap(file);
  let scale = Math.min(1, limits.side / Math.max(picture.width, picture.height));
  for (;;) {
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(picture.width * scale));
    canvas.height = Math.max(1, Math.round(picture.height * scale));
    const context = canvas.getContext("2d");
    if (context === null) throw new Error("no canvas");
    // What is transparent would be black.
    context.fillStyle = "#fff";
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(picture, 0, 0, canvas.width, canvas.height);
    const blob = await new Promise<Blob | null>((done) => canvas.toBlob(done, "image/jpeg", limits.quality));
    if (blob === null) throw new Error("no picture");
    if (blob.size <= limits.bytes) return new Uint8Array(await blob.arrayBuffer());
    scale *= 0.8;
  }
}
