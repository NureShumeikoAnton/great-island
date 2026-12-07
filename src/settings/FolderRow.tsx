import { useTranslation } from "react-i18next";
import { api, type Place } from "../api";
import { Mini, Row } from "./ui";

/** `path` empty = the default folder, `fallback`. */
export function FolderRow({
  path,
  fallback,
  place,
  onChange,
}: {
  path: string;
  fallback: string;
  place: Place;
  onChange: (path: string) => void;
}) {
  const { t } = useTranslation();
  return (
    <Row
      label={t("folder.title")}
      sub={<span title={path || fallback}>{path || t("folder.default_path", { path: fallback })}</span>}
      className="folder"
    >
      <Mini onClick={() => void api.pickFolder(path, place).then((dir) => dir && onChange(dir))}>
        {t("folder.choose")}
      </Mini>
      {path && <Mini onClick={() => onChange("")}>{t("folder.reset")}</Mini>}
    </Row>
  );
}
