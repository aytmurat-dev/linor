import type { LockPolicy } from "@linor/proto";
import { Button, Card, Segments, t } from "@linor/ui-kit";
import { useId, useRef, useState } from "react";
import { toJpeg } from "../wallpaper";

/** The limits of `linor_core::consts`. */
const PICTURE = { side: 1920, bytes: 256 * 1024, quality: 0.75 };
const MAX_TRANSPARENCY = 80;
const FIRST: LockPolicy = { color: "#FFC21A", transparency: 0, picture: "" };
const COLORS = [
  ["#FFC21A", "yellow"],
  ["#2438C4", "blue"],
  ["#00704A", "green"],
  ["#C4125A", "pink"],
  ["#17171C", "black"],
  ["#FFFFFF", "white"],
] as const;

const base64 = (bytes: Uint8Array) => btoa(Array.from(bytes, (byte) => String.fromCharCode(byte)).join(""));

/** Any desktop: something has to shine through the colour. */
const Desktop = () => (
  <svg aria-hidden viewBox="0 0 160 90" preserveAspectRatio="xMidYMid slice" className="absolute inset-0 size-full">
    <path fill="#3C6A96" d="M0 0h160v90H0z" />
    <path fill="#fff" d="M6 6h7v5H6zM6 17h7v5H6zM6 28h7v5H6zM26 9h104v66H26z" />
    <path fill="#D3DAE5" d="M26 9h104v6H26z" />
    <path fill="#55565E" d="M32 21h30v2H32zM36 27h44v2H36zM36 33h26v2H36zM36 39h52v2H36zM32 45h18v2H32zM36 51h38v2H36zM36 57h22v2H36zM32 63h34v2H32z" />
    <path fill="#2438C4" d="M66 21h16v2H66zM66 33h20v2H66zM78 51h24v2H78z" />
    <path fill="#E9EDF3" d="M0 84h160v6H0z" />
    <path fill="#00704A" d="M146 85.5h3v3h-3z" />
  </svg>
);

/** The same as `linor_core::lock_screen` draws. */
const Lock = () => (
  <svg aria-hidden viewBox="10 0 180 232" className="relative h-[56%]">
    <path fill="none" stroke="#fff" strokeWidth="50" d="M56 116V74a44 44 0 0 1 88 0v42" />
    <path fill="#fff" d="M12 92h176v138H12z" />
    <path fill="none" stroke="#17171C" strokeWidth="28" d="M56 116V74a44 44 0 0 1 88 0v42" />
    <path fill="#17171C" d="M23 103h154v116H23z" />
    <path fill="#fff" d="M100 138a15 15 0 0 0-8 27.7V188h16v-22.3a15 15 0 0 0-8-27.7z" />
  </svg>
);

/** What the students see on a locked screen (1.5.8). */
export function LockCard({ lock, onChange }: { lock: LockPolicy; onChange: (part: Partial<LockPolicy>) => void }) {
  const [asked, setAsked] = useState(false);
  /** Comes back when a colour was only tried. */
  const [last, setLast] = useState("");
  const [bad, setBad] = useState(false);
  const [working, setWorking] = useState(false);
  const file = useRef<HTMLInputElement>(null);
  const id = useId();
  const mode = asked || lock.picture !== "" ? "picture" : "color";

  const setMode = (next: "color" | "picture") => {
    setAsked(next === "picture");
    setBad(false);
    if (next === "picture" && lock.picture === "" && last !== "") onChange({ picture: last });
    if (next === "color" && lock.picture !== "") {
      setLast(lock.picture);
      onChange({ picture: "" });
    }
  };
  const take = async (picture: File) => {
    setWorking(true);
    setBad(false);
    try {
      onChange({ picture: base64(await toJpeg(picture, PICTURE)) });
    } catch {
      setBad(true);
    }
    setWorking(false);
  };
  const isFirst = mode === "color" && lock.color.toUpperCase() === FIRST.color && lock.transparency === 0;
  return (
    <Card title={t("lockscreen.title")} help={t("lockscreen.help")}>
      <div className="flex flex-wrap items-start gap-x-8 gap-y-6">
        <div
          role="img"
          aria-label={t("lockscreen.preview")}
          className="relative flex aspect-video min-w-0 flex-[999_1_25rem] items-center justify-center overflow-hidden rounded-lg ring-1 ring-line"
        >
          <Desktop />
          {lock.picture === "" ? (
            <div className="absolute inset-0" style={{ background: lock.color, opacity: 1 - lock.transparency / 100 }} />
          ) : (
            <img src={`data:image/jpeg;base64,${lock.picture}`} alt="" className="absolute inset-0 size-full object-cover" />
          )}
          <Lock />
        </div>
        <div className="flex max-w-85 flex-[1_1_18.5rem] flex-col items-start gap-5.5">
          <Segments
            label={t("lockscreen.ground")}
            value={mode}
            options={[
              { value: "color", text: t("lockscreen.color") },
              { value: "picture", text: t("lockscreen.picture") },
            ]}
            onChange={setMode}
          />
          {mode === "color" ? (
            <>
              <div role="group" aria-label={t("lockscreen.color")} className="flex flex-wrap gap-1.5">
                {COLORS.map(([color, name]) => (
                  <button
                    key={color}
                    type="button"
                    aria-label={t(`lockscreen.${name}`)}
                    title={t(`lockscreen.${name}`)}
                    aria-pressed={lock.color.toUpperCase() === color}
                    onClick={() => onChange({ color })}
                    className="size-11 rounded-lg border border-ink/25 aria-pressed:ring-3 aria-pressed:ring-ink aria-pressed:ring-offset-2"
                    style={{ background: color }}
                  />
                ))}
              </div>
              <label className="flex items-center gap-3 font-semibold">
                <input
                  type="color"
                  value={lock.color}
                  onChange={(e) => onChange({ color: e.target.value.toUpperCase() })}
                  className="size-11 rounded-md border-[1.5px] border-field bg-white p-0.75"
                />
                {t("lockscreen.other_color")}
              </label>
              <div className="w-full">
                <span className="flex justify-between font-semibold">
                  <label htmlFor={id}>{t("lockscreen.transparency")}</label>
                  <span aria-hidden className="tabular-nums">{lock.transparency}%</span>
                </span>
                <input
                  id={id}
                  type="range"
                  min={0}
                  max={MAX_TRANSPARENCY}
                  step={5}
                  value={lock.transparency}
                  aria-valuetext={`${lock.transparency}%`}
                  aria-describedby={`${id}-help`}
                  onChange={(e) => onChange({ transparency: Number(e.target.value) })}
                  className="my-1 h-7 w-full accent-ink"
                />
                <p id={`${id}-help`} className="min-h-10 text-sm text-muted">
                  {t(lock.transparency > 0 ? "lockscreen.seen" : "lockscreen.unseen")}
                </p>
              </div>
            </>
          ) : (
            <div className="flex flex-col items-start gap-3">
              <Button kind="secondary" icon="picture" disabled={working} onClick={() => file.current?.click()}>
                {working ? t("common.wait") : t(lock.picture === "" ? "wallpaper.choose" : "wallpaper.choose_other")}
              </Button>
              <p className="text-sm text-muted">{t("lockscreen.picture_help")}</p>
              {bad && (
                <p role="alert" className="font-bold text-danger">
                  {t("error.picture_bad")}
                </p>
              )}
              <input
                ref={file}
                type="file"
                hidden
                aria-label={t("wallpaper.choose")}
                accept="image/png,image/jpeg"
                onChange={(e) => {
                  const [picture] = e.target.files ?? [];
                  // The same file may be chosen again.
                  e.target.value = "";
                  if (picture) void take(picture);
                }}
              />
            </div>
          )}
          <Button
            kind="secondary"
            icon="restore"
            disabled={isFirst}
            onClick={() => {
              setMode("color");
              onChange(FIRST);
            }}
          >
            {t("lockscreen.reset")}
          </Button>
        </div>
      </div>
    </Card>
  );
}
