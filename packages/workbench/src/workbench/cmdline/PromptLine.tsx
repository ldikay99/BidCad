import { WithTooltip } from "@bidcad/ui-kit";
import { useEngineSession, useEngineState } from "../../engine/index.ts";
import { useI18n } from "../../i18n/index.ts";
import { splitKeywords } from "./autocomplete.ts";

/**
 * The prompt as the engine wrote it ("LINE Specify next point or [Undo/Close]:"), with each keyword
 * clickable: a click answers the prompt with that keyword (the engine decides what it means). The
 * keywords keep the focus where it is, so typing continues in the command line.
 */
export function PromptLine() {
  const { t } = useI18n();
  const session = useEngineSession();
  const engineText = useEngineState((s) => s.promptText);
  // The idle prompt is the one line the interface owns; the running commands' prompts stay as the engine words them.
  const text = engineText === "Command:" ? t("Command:") : engineText;
  const keywords = useEngineState((s) => s.prompt?.keywords);
  const parts = keywords === undefined ? null : splitKeywords(text, keywords);
  if (parts === null) {
    return <span className="shrink-0 whitespace-pre-wrap text-cmd-prompt">{text}</span>;
  }
  return (
    <span className="shrink-0 whitespace-pre-wrap text-cmd-prompt">
      {parts.before}[
      {parts.keywords.map((keyword, i) => (
        <span key={keyword}>
          {i > 0 ? "/" : null}
          <WithTooltip label={t("Choose {option}", { option: keyword })} side="top">
            <button
              type="button"
              tabIndex={-1}
              className="cursor-pointer text-cmd-keyword underline-offset-2 hover:underline"
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => void session.answerKeyword(keyword)}
            >
              {keyword}
            </button>
          </WithTooltip>
        </span>
      ))}
      ]{parts.after}
    </span>
  );
}
