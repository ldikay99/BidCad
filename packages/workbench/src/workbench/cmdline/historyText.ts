/** The word the engine writes in front of every command it echoes (`Command: LINE`). */
const ENGINE_WORD = "Command:";

/**
 * The text of one history line in the language in force. The engine logs its echo lines in English, so a line
 * written before a language change would keep the old word; the word is translated when the line is shown.
 * `commandWord` is `t("Command:")`. Every other line is shown as the engine wrote it.
 */
export function historyLineText(text: string, commandWord: string): string {
  if (!text.startsWith(`${ENGINE_WORD} `)) return text;
  return `${commandWord}${text.slice(ENGINE_WORD.length)}`;
}
