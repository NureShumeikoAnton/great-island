import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, PRINT_SCREEN, type Hotkey, type KeyCheck } from "../api";
import { useSettings } from "./state";
import { Mini } from "./ui";

const MODIFIERS = ["ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight"];

const isPrintScreen = (key: Hotkey | null) =>
  key !== null && key.code === PRINT_SCREEN.code && !key.ctrl && !key.alt && !key.shift && !key.win;

function held(e: KeyboardEvent): string {
  const names = [
    [e.metaKey, "Win"],
    [e.ctrlKey, "Ctrl"],
    [e.altKey, "Alt"],
    [e.shiftKey, "Shift"],
  ]
    .filter(([on]) => on)
    .map(([, name]) => name);
  return names.length ? `${names.join(" + ")} + …` : "";
}

const same = (a: Hotkey | null, b: Hotkey | null) =>
  a !== null &&
  b !== null &&
  a.code === b.code &&
  a.ctrl === b.ctrl &&
  a.alt === b.alt &&
  a.shift === b.shift &&
  a.win === b.win;

interface Props {
  label: string;
  /** A line under the label, as other rows have. */
  sub?: string;
  value: Hotkey | null;
  onChange: (key: Hotkey | null) => void;
  printScreen: boolean;
  /** Which key this is: "shot", "area", "record", "scan" or "<app>/<field>". */
  owner: string;
}

/** A key set somewhere in the settings, and what says it is taken by it. */
interface Held {
  owner: string;
  key: Hotkey | null;
  taken: string;
}

/** Every key of the island and of its apps, as this window holds them now (not yet written
 *  ones too): the same combination can't be given to two of them. */
function useHeld(): Held[] {
  const { t } = useTranslation();
  const { settings, apps, appValue } = useSettings();
  const own: Held[] = [
    { owner: "shot", key: settings.screenshotKey, taken: t("hotkey.same_as_shot") },
    { owner: "area", key: settings.areaKey, taken: t("hotkey.same_as_area") },
    { owner: "record", key: settings.recordKey, taken: t("hotkey.same_as_record") },
    { owner: "scan", key: settings.scanKey, taken: t("hotkey.same_as_scan") },
  ];
  const ofApps = apps.flatMap((app) =>
    app.fields
      .filter((field) => field.kind === "hotkey")
      .map((field) => {
        const value = appValue(app, field.key);
        return {
          owner: `${app.id}/${field.key}`,
          key: isHotkey(value) ? value : null,
          taken: t("hotkey.same_as_app", { app: app.title }),
        };
      }),
  );
  return [...own, ...ofApps];
}

export const isHotkey = (value: unknown): value is Hotkey =>
  typeof value === "object" && value !== null && typeof (value as Hotkey).code === "string";

/** A row of a settings group: the key, and the buttons to change it. */
export function HotkeyField({ label, sub, value, onChange, printScreen, owner }: Props) {
  const { t } = useTranslation();
  const others = useHeld().filter((held) => held.owner !== owner);
  // A file written before keys were checked against each other can hold the same key twice.
  const clash = others.find((other) => same(value, other.key));
  const [check, setCheck] = useState<KeyCheck | null>(null);
  const [recording, setRecording] = useState(false);
  const [typed, setTyped] = useState("");
  const [error, setError] = useState("");
  const [releaseFailed, setReleaseFailed] = useState(false);

  const problemText = (problem: NonNullable<KeyCheck["problem"]>, keyLabel: string) => {
    switch (problem) {
      case "unknown":
        return t("hotkey.problem_unknown");
      case "tooPlain":
        return t("hotkey.problem_too_plain", { label: keyLabel });
      case "busy":
        return t("hotkey.problem_busy", { label: keyLabel });
    }
  };

  const recheck = () => {
    if (value) void api.checkHotkey(value, owner).then(setCheck);
    else setCheck(null);
  };
  useEffect(recheck, [value, owner]);

  useEffect(() => {
    if (!recording) return;
    const stop = () => {
      setRecording(false);
      setTyped("");
    };
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      // PrtSc reaches the window only on key release; other keys on key press.
      const done = e.type === "keydown" ? e.code !== "PrintScreen" : e.code === "PrintScreen";
      if (!done || MODIFIERS.includes(e.code)) {
        setTyped(held(e));
        return;
      }
      if (e.code === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
        stop();
        return;
      }
      const key: Hotkey = { code: e.code, ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, win: e.metaKey };
      const taken = others.find((other) => same(key, other.key));
      if (taken) {
        setError(taken.taken);
        setTyped("");
        return;
      }
      void api.checkHotkey(key, owner).then((result) => {
        if (result.problem) {
          setError(problemText(result.problem, result.label));
          setTyped("");
          return;
        }
        setError("");
        onChange(key);
        stop();
      });
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("keyup", onKey, true);
    window.addEventListener("blur", stop);
    return () => {
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("keyup", onKey, true);
      window.removeEventListener("blur", stop);
    };
  }, [recording, onChange, others, owner, t]);

  const release = async () => {
    const done = await api.releasePrintScreen();
    setReleaseFailed(!done);
    recheck();
  };

  const shown = recording ? typed || t("hotkey.press") : (check?.label ?? (value ? "…" : t("hotkey.none")));

  const canPrintScreen =
    printScreen && !isPrintScreen(value) && !others.some((other) => same(PRINT_SCREEN, other.key));

  return (
    <div className="row block noicon">
      <div className="line">
        <span className="label">
          {label}
          {sub && <small>{sub}</small>}
        </span>
        <span className={`kbd ${recording ? "recording" : ""} ${!recording && !value ? "none" : ""}`}>{shown}</span>
        <Mini
          onClick={() => {
            setError("");
            setRecording(!recording);
            setTyped("");
          }}
        >
          {recording ? t("hotkey.cancel") : t("hotkey.change")}
        </Mini>
        {!recording && canPrintScreen && <Mini onClick={() => onChange(PRINT_SCREEN)}>PrtSc</Mini>}
        {!recording && value && <Mini onClick={() => onChange(null)}>{t("hotkey.remove")}</Mini>}
      </div>
      {recording && <span className="note">{t("hotkey.recording_hint")}</span>}
      {error && <span className="note warn">{error}</span>}
      {!recording && clash && <span className="note warn">{clash.taken}</span>}
      {!recording && !clash && check?.problem && (
        <span className="note warn">{problemText(check.problem, check.label)}</span>
      )}
      {!recording && printScreen && check?.snipping && (
        <span className="note warn">
          {t("hotkey.snipping")}{" "}
          <button className="link" onClick={() => void release()}>
            {t("hotkey.release")}
          </button>
          {releaseFailed && ` ${t("hotkey.release_failed")}`}
        </span>
      )}
    </div>
  );
}
