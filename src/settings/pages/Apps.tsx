// Apps & Connectors: a switch per app, a page for an app with settings of its own, the terms a
// connector shows before it is turned on, and a lookup page for a long list (a place). The list,
// the titles and the fields come from the island's catalog (`list_apps`), so a new app needs
// nothing here but its icon.

import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { api, type AppView, type Choice, type FieldView, type Hotkey } from "../../api";
import { HotkeyField } from "../HotkeyField";
import { Glyph, Tile, type GlyphName } from "../icons";
import { useNav } from "../Navigator";
import { useSettings } from "../state";
import { Group, Mini, RadioRow, Row, Segmented, Stepper, Switch, ToggleRow } from "../ui";

/** The island's tile has the same glyph and color (`island/view/app.rs`). */
const ICONS: Record<AppView["icon"], { glyph: GlyphName; color: string }> = {
  calculator: { glyph: "calculator", color: "var(--c-orange)" },
  siren: { glyph: "siren", color: "var(--c-red)" },
  clock: { glyph: "clock", color: "var(--c-indigo)" },
  replay: { glyph: "replay", color: "var(--c-pink)" },
};

const isHotkey = (value: unknown): value is Hotkey =>
  typeof value === "object" && value !== null && typeof (value as Hotkey).code === "string";

/** A choice of this many options or fewer fits a row as a segmented control. */
const SEGMENTS = 3;

const hasSettings = (app: AppView) => app.connector !== null || app.fields.length > 0;

/** Turning a connector on asks for its terms first; turning it off doesn't. */
function useSwitch(): {
  terms: ReactNode;
  set: (app: AppView, on: boolean) => void;
} {
  const { setAppOn, appValue } = useSettings();
  const { go } = useNav();
  const [asking, setAsking] = useState<AppView | null>(null);
  const set = (app: AppView, on: boolean) => {
    if (on && app.connector) setAsking(app);
    else setAppOn(app.id, on);
  };
  const terms = asking && (
    <TermsDialog
      app={asking}
      onCancel={() => setAsking(null)}
      onConfirm={() => {
        setAppOn(asking.id, true);
        setAsking(null);
        // A connector that has nothing to watch yet goes to where it is chosen.
        const lookup = asking.fields.find((f) => f.kind === "lookup");
        if (lookup && !appValue(asking, lookup.key)) go({ id: "lookup", param: `${asking.id}/${lookup.key}` });
      }}
    />
  );
  return { terms, set };
}

export function AppsPage() {
  const { t } = useTranslation();
  const { go } = useNav();
  const { apps, appOn } = useSettings();
  const { terms, set } = useSwitch();
  const row = (app: AppView) =>
    hasSettings(app) ? (
      <Row key={app.id} icon={ICONS[app.icon]} label={app.title} opens onClick={() => go({ id: "app", param: app.id })}>
        <Switch on={appOn(app)} onChange={(on) => set(app, on)} />
      </Row>
    ) : (
      <ToggleRow key={app.id} icon={ICONS[app.icon]} label={app.title} on={appOn(app)} onChange={(on) => set(app, on)} />
    );
  const plain = apps.filter((app) => !app.connector);
  const connectors = apps.filter((app) => app.connector);
  return (
    <>
      <Group title={t("apps.apps")} footer={t("apps.apps_footer")}>
        {plain.map(row)}
      </Group>
      {connectors.length > 0 && (
        <Group title={t("apps.connectors")} footer={t("apps.connectors_footer")}>
          {connectors.map(row)}
        </Group>
      )}
      {terms}
    </>
  );
}

export function AppPage({ id }: { id: string }) {
  const { t } = useTranslation();
  const { go } = useNav();
  const { apps, appOn } = useSettings();
  const { terms, set } = useSwitch();
  const app = apps.find((a) => a.id === id);
  if (!app) return null;
  // Fields are grouped where a field starts a group; the first group has the switch.
  const groups: { title: string; fields: FieldView[] }[] = [];
  for (const field of app.fields) {
    if (field.group !== null || groups.length === 0) groups.push({ title: field.group ?? "", fields: [] });
    groups[groups.length - 1].fields.push(field);
  }
  return (
    <>
      {app.connector && <ServiceHead app={app} />}
      <Group footer={app.connector ? undefined : t("apps.app_footer")} plain>
        <ToggleRow label={app.title} on={appOn(app)} onChange={(on) => set(app, on)} />
        {app.connector && <Row label={t("apps.terms")} opens onClick={() => go({ id: "terms", param: app.id })} />}
      </Group>
      {groups.map((group, i) => (
        <Group key={i} title={group.title || undefined} plain>
          {group.fields.map((field) => (
            <FieldRow key={field.key} app={app} field={field} />
          ))}
        </Group>
      ))}
      {terms}
    </>
  );
}

function ServiceHead({ app }: { app: AppView }) {
  const service = app.connector!;
  return (
    <div className="service-head">
      <Tile glyph={ICONS[app.icon].glyph} color={ICONS[app.icon].color} />
      <span className="service-text">
        <span className="service-name">{app.title}</span>
        <button className="service-link" onClick={() => void api.openAppSite(app.id)}>
          {service.provider} · {new URL(service.site).host}
        </button>
      </span>
    </div>
  );
}

/** What is said before the switch turns on, and on its own page afterwards. */
function TermsText({ app }: { app: AppView }) {
  const { t } = useTranslation();
  const service = app.connector!;
  return (
    <div className="terms">
      <p>{t("apps.terms_intro", { provider: service.provider })}</p>
      <h3>{t("apps.terms_sends")}</h3>
      <ol>
        {service.sends.map((line, i) => (
          <li key={i}>{line}</li>
        ))}
      </ol>
      {service.note && <p className="muted">{service.note}</p>}
    </div>
  );
}

function TermsDialog({ app, onCancel, onConfirm }: { app: AppView; onCancel: () => void; onConfirm: () => void }) {
  const { t } = useTranslation();
  useEffect(() => {
    // Esc closes the dialog, not the page under it.
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopImmediatePropagation();
      onCancel();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onCancel]);
  return (
    <div className="dim" onClick={onCancel}>
      <div className="dialog" role="dialog" aria-modal="true" aria-label={t("apps.terms")} onClick={(e) => e.stopPropagation()}>
        <ServiceHead app={app} />
        <div className="dialog-body">
          <TermsText app={app} />
        </div>
        <div className="dialog-foot">
          <button className="btn" onClick={onCancel}>
            {t("apps.cancel")}
          </button>
          <button className="btn primary" onClick={onConfirm}>
            {t("apps.confirm")}
          </button>
        </div>
      </div>
    </div>
  );
}

export function TermsPage({ id }: { id: string }) {
  const { apps } = useSettings();
  const app = apps.find((a) => a.id === id);
  if (!app?.connector) return null;
  return (
    <>
      <ServiceHead app={app} />
      <section className="group">
        <div className="card">
          <TermsText app={app} />
        </div>
      </section>
    </>
  );
}

function FieldRow({ app, field }: { app: AppView; field: FieldView }) {
  const { t } = useTranslation();
  const { go } = useNav();
  const { settings, appValue, setAppValue } = useSettings();
  const value = appValue(app, field.key);
  const [shown, setShown] = useState<Choice | null>(null);
  useEffect(() => {
    if (field.kind !== "lookup" || typeof value !== "string" || !value) return setShown(null);
    let live = true;
    void api.appDescribe(app.id, field.key, value).then((c) => live && setShown(c));
    return () => {
      live = false;
    };
  }, [app.id, field.key, field.kind, value]);
  switch (field.kind) {
    case "toggle":
      return (
        <ToggleRow
          label={field.label}
          sub={field.sub || undefined}
          on={value === true}
          onChange={(on) => setAppValue(app.id, field.key, on)}
        />
      );
    case "lookup":
      return (
        <Row
          label={field.label}
          sub={field.sub || undefined}
          value={shown ? shown.label : <span className="accent">{t("apps.not_chosen")}</span>}
          opens
          onClick={() => go({ id: "lookup", param: `${app.id}/${field.key}` })}
        />
      );
    case "choice": {
      const current = typeof value === "string" ? value : String(field.default);
      if (field.options.length <= SEGMENTS) {
        return (
          <Row label={field.label} sub={field.sub || undefined}>
            <Segmented
              value={current}
              options={field.options}
              onChange={(v) => setAppValue(app.id, field.key, v)}
            />
          </Row>
        );
      }
      return (
        <Row
          label={field.label}
          sub={field.sub || undefined}
          value={field.options.find((o) => o.value === current)?.label ?? ""}
          opens
          onClick={() => go({ id: "choice", param: `${app.id}/${field.key}` })}
        />
      );
    }
    case "lookups":
      return <LookupsRows app={app} field={field} />;
    case "number":
      return (
        <Row label={field.label} sub={field.sub || undefined}>
          <Stepper
            value={typeof value === "number" ? value : Number(field.default)}
            min={field.min}
            max={field.max}
            unit={field.unit}
            onChange={(v) => setAppValue(app.id, field.key, v)}
          />
        </Row>
      );
    case "hotkey":
      return (
        <HotkeyField
          label={field.label}
          sub={field.sub || undefined}
          value={isHotkey(value) ? value : null}
          onChange={(key) => setAppValue(app.id, field.key, key)}
          printScreen={false}
          others={[
            { key: settings.screenshotKey, is: "shot" },
            { key: settings.areaKey, is: "area" },
            { key: settings.recordKey, is: "record" },
            { key: settings.scanKey, is: "scan" },
          ]}
        />
      );
    // Drawn with the first app that declares one.
    default:
      return null;
  }
}

/** The items chosen so far, each with its Remove, and Add while there is room. */
function LookupsRows({ app, field }: { app: AppView; field: FieldView }) {
  const { t } = useTranslation();
  const { go } = useNav();
  const { appValue, setAppValue } = useSettings();
  const raw = appValue(app, field.key);
  const items = Array.isArray(raw) ? raw.filter((v): v is string => typeof v === "string") : [];
  // The list's content, not its identity: a new array of the same items is no change.
  const joined = items.join("\n");
  const [shown, setShown] = useState<Record<string, Choice | null>>({});
  useEffect(() => {
    const list = joined ? joined.split("\n") : [];
    let live = true;
    void Promise.all(list.map((v) => api.appDescribe(app.id, field.key, v))).then(
      (found) => live && setShown(Object.fromEntries(list.map((v, i) => [v, found[i]]))),
    );
    return () => {
      live = false;
    };
  }, [app.id, field.key, joined]);
  return (
    <>
      {items.map((v) => (
        <Row key={v} label={shown[v]?.label ?? v} sub={shown[v]?.detail || undefined}>
          <Mini onClick={() => setAppValue(app.id, field.key, items.filter((x) => x !== v))}>
            {t("apps.remove_item")}
          </Mini>
        </Row>
      ))}
      {items.length < field.max && (
        <Row
          label={<span className="accent">{t("apps.add_item")}</span>}
          onClick={() => go({ id: "lookup", param: `${app.id}/${field.key}` })}
        />
      )}
    </>
  );
}

/** `param` is "app/key": the options of a long choice, one picked. */
export function ChoicePage({ param }: { param: string }) {
  const { back } = useNav();
  const { apps, appValue, setAppValue } = useSettings();
  const [id, key] = param.split("/");
  const app = apps.find((a) => a.id === id);
  const field = app?.fields.find((f) => f.key === key);
  if (!app || !field) return null;
  const current = appValue(app, key) ?? field.default;
  return (
    <Group plain>
      {field.options.map((option) => (
        <RadioRow
          key={option.value}
          label={option.label}
          on={option.value === current}
          onClick={() => {
            setAppValue(id, key, option.value);
            back();
          }}
        />
      ))}
    </Group>
  );
}

/** `param` is "app/key". */
export function LookupPage({ param }: { param: string }) {
  const { t } = useTranslation();
  const { back } = useNav();
  const { apps, appValue, setAppValue } = useSettings();
  const [id, key] = param.split("/");
  const app = apps.find((a) => a.id === id);
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<Choice[]>([]);
  useEffect(() => {
    let live = true;
    void api.appLookup(id, key, query).then((list) => live && setFound(list));
    return () => {
      live = false;
    };
  }, [id, key, query]);
  if (!app) return null;
  const many = app.fields.find((f) => f.key === key)?.kind === "lookups";
  const chosen = appValue(app, key);
  const list = many && Array.isArray(chosen) ? chosen : [];
  return (
    <>
      <label className="search">
        <Glyph name="search" size={15} />
        <input
          autoFocus
          value={query}
          placeholder={t("apps.search")}
          aria-label={t("apps.search")}
          onChange={(e) => setQuery(e.target.value)}
        />
      </label>
      <Group plain>
        {found.length === 0 && <Row label={<span className="muted">{t("apps.nothing_found")}</span>} />}
        {found.map((choice) => (
          <Row
            key={choice.value}
            label={choice.label}
            sub={choice.detail || undefined}
            onClick={() => {
              // A list takes one more, never the same twice; a single lookup is replaced.
              setAppValue(id, key, many ? [...list.filter((v) => v !== choice.value), choice.value] : choice.value);
              back();
            }}
          >
            <span className="radio">
              {(many ? list.includes(choice.value) : choice.value === chosen) && <Glyph name="check" />}
            </span>
          </Row>
        ))}
      </Group>
    </>
  );
}
