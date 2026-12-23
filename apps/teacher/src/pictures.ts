import { create } from "zustand";

/** Last small picture of every computer as an address for `<img>`. Memory only (4.2.10). */
export const usePictures = create<Record<string, string>>()(() => ({}));

/** Shows a new picture and frees the old one; an empty picture only removes it. */
export function putPicture(agentPk: string, jpeg: Uint8Array<ArrayBuffer>): void {
  const { [agentPk]: old, ...rest } = usePictures.getState();
  if (jpeg.length > 0) {
    rest[agentPk] = URL.createObjectURL(new Blob([jpeg], { type: "image/jpeg" }));
  }
  usePictures.setState(rest, true);
  if (old !== undefined) URL.revokeObjectURL(old);
}
