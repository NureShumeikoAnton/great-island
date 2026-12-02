import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { api, type ReplayTestView } from "../../api";
import { useSettings } from "../state";
import { Group, Row } from "../ui";

/** The test runs in a process of its own: the page looks at it this often. */
const POLL_MS = 1000;

/** Tests for the developer: what they find goes into a report the user sends by hand. */
export function DeveloperPage() {
  const { t } = useTranslation();
  const { toast } = useSettings();
  const [test, setTest] = useState<ReplayTestView | null>(null);
  // Set from the press until the test's own process says it runs.
  const [starting, setStarting] = useState(false);

  useEffect(() => {
    let live = true;
    const read = () =>
      api.replayTestStatus().then(
        (view) => {
          if (!live) return;
          setTest(view);
          if (view.running) setStarting(false);
        },
        () => {},
      );
    void read();
    const id = window.setInterval(() => void read(), POLL_MS);
    return () => {
      live = false;
      window.clearInterval(id);
    };
  }, []);

  const running = starting || (test?.running ?? false);

  const start = async () => {
    setStarting(true);
    if (!(await api.startReplayTest())) {
      setStarting(false);
      toast(t("developer.start_failed"), false);
    }
  };

  let value = null;
  if (running)
    value = (
      <>
        <span className="spin" />
        {t("developer.running")}
      </>
    );
  else if (test?.ready) value = <span className="good">{t("developer.ready")}</span>;

  return (
    <>
      <Group title={t("developer.replay")} footer={t("developer.replay_footer")}>
        <Row
          label={t("developer.replay_run")}
          sub={t("developer.replay_sub")}
          value={value ?? undefined}
          className={running ? "disabled" : ""}
          onClick={running ? undefined : () => void start()}
        />
        {test?.ready && !running && (
          <Row
            label={t("developer.show")}
            external
            onClick={() => void api.showReplayTest().then((shown) => shown || toast(t("developer.show_failed"), false))}
          />
        )}
      </Group>
    </>
  );
}
