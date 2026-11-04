import {
  Button,
  Combobox,
  Field,
  FieldGroup,
  Input,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@bidcad/ui-kit";
import { useId, useMemo, useRef, useState } from "react";
import { type EngineSession, useEngineSession, useEngineState } from "../../../engine/index.ts";
import { useI18n } from "../../../i18n/index.ts";
import { DialogFrame } from "../common/DialogFrame.tsx";
import { errorText } from "../common/errors.ts";
import { Loaded } from "../common/Loaded.tsx";
import { useEngineLoad } from "../common/useEngineLoad.ts";
import { commandFromInput } from "../shortcuts/model.ts";
import {
  type AliasEntry,
  aliasChanges,
  builtInAliases,
  normalizeAlias,
  pgpText,
  userAliasesFromEngine,
  validAlias,
  warningsFromEngine,
} from "./model.ts";

async function loadAliases(session: EngineSession): Promise<AliasEntry[]> {
  return userAliasesFromEngine(await session.runCommand("aliasedit", {}));
}

/**
 * Command Aliases: the short names typed at the command line. The person's own aliases are edited here
 * (and loaded from or saved to a `.pgp` file); the aliases the commands come with are listed beside them.
 * OK sends one `aliasedit` call with what was added, changed and removed.
 */
export function AliasesDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const { state } = useEngineLoad(loadAliases);
  return (
    <Loaded
      state={state}
      frame={{
        title: t("Command Aliases"),
        description: t("Edit the short names that run commands."),
        size: "lg",
        onClose,
      }}
    >
      {(aliases) => <AliasesForm initial={aliases} onClose={onClose} />}
    </Loaded>
  );
}

function AliasesForm({ initial, onClose }: { initial: AliasEntry[]; onClose: () => void }) {
  const { t } = useI18n();
  const session = useEngineSession();
  const commands = useEngineState((s) => s.commands);
  const [saved, setSaved] = useState(initial);
  const [aliases, setAliases] = useState(initial);
  const [alias, setAlias] = useState("");
  const [command, setCommand] = useState("");
  const [filter, setFilter] = useState("");
  const [notice, setNotice] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const ids = { alias: useId(), command: useId(), filter: useId() };

  const changes = aliasChanges(saved, aliases);
  // Suggestions are built once per command list; the list itself mounts only while it is open.
  const commandOptions = useMemo(
    () => commands.map((c) => ({ value: c.id, label: c.id, description: c.label })),
    [commands],
  );
  const commandHaystack = useMemo(
    () => new Map(commands.map((c) => [c.id, [c.id, c.label, ...c.aliases].join("\n").toLowerCase()])),
    [commands],
  );
  const target = commandFromInput(command, commands);
  const clash = aliases.some((a) => a.alias === normalizeAlias(alias));
  const canAdd = validAlias(alias) && target !== undefined;
  const builtIn = builtInAliases(commands).filter(
    (a) =>
      filter === "" || a.alias.includes(filter.toLowerCase()) || a.command.includes(filter.toLowerCase()),
  );

  const add = () => {
    if (target === undefined || !validAlias(alias)) return;
    const name = normalizeAlias(alias);
    setAliases((all) =>
      [...all.filter((a) => a.alias !== name), { alias: name, command: target.id }].sort((a, b) =>
        a.alias.localeCompare(b.alias),
      ),
    );
    setAlias("");
    setCommand("");
  };

  const apply = async () => {
    if (changes === null) return;
    const answer = await session.runCommand("aliasedit", changes);
    const fresh = userAliasesFromEngine(answer);
    setSaved(fresh);
    setAliases(fresh);
  };

  const loadFile = async (file: File | undefined) => {
    if (file === undefined) return;
    try {
      const answer = await session.runCommand("aliasedit", { text: await file.text() });
      const fresh = userAliasesFromEngine(answer);
      setSaved(fresh);
      setAliases(fresh);
      const warnings = warningsFromEngine(answer);
      setNotice(
        warnings.length === 0
          ? t("The aliases of the file are loaded.")
          : t("The aliases of the file are loaded; {warning}", { warning: warnings[0] ?? "" }),
      );
    } catch (e) {
      setNotice(errorText(e));
    }
  };

  const saveFile = () => {
    const url = URL.createObjectURL(new Blob([pgpText(aliases)], { type: "text/plain" }));
    const link = document.createElement("a");
    link.href = url;
    link.download = "aliases.pgp";
    link.click();
    URL.revokeObjectURL(url);
  };

  return (
    <DialogFrame
      title={t("Command Aliases")}
      description={t("Edit the short names that run commands.")}
      size="lg"
      bodyClassName="h-[480px] max-h-[80vh] px-5 py-4"
      onClose={onClose}
      onApply={apply}
      unchanged={changes === null}
      extraButtons={
        <>
          <Button onClick={() => fileInput.current?.click()}>{t("Load file…")}</Button>
          <Button disabled={aliases.length === 0} onClick={saveFile}>
            {t("Save file")}
          </Button>
          <input
            ref={fileInput}
            type="file"
            accept=".pgp,.txt"
            hidden
            aria-label={t("Alias file")}
            onChange={(event) => {
              void loadFile(event.target.files?.[0]);
              event.target.value = "";
            }}
          />
        </>
      }
    >
      <Tabs defaultValue="mine" className="flex min-h-0 flex-1 flex-col">
        <TabsList>
          <TabsTrigger value="mine">{t("My aliases")}</TabsTrigger>
          <TabsTrigger value="builtin">{t("Built-in aliases")}</TabsTrigger>
        </TabsList>
        <TabsContent value="mine" className="flex min-h-0 flex-1 flex-col gap-3 pt-3">
          <div className="min-h-0 flex-1 overflow-auto rounded-bc border border-field-border bg-field">
            {aliases.length === 0 ? (
              <p role="status" className="p-3 text-text-dim">
                {t("No aliases of your own yet.")}
              </p>
            ) : (
              <table aria-label={t("My aliases")} className="w-full border-collapse text-ui">
                <thead className="sticky top-0 bg-chrome-alt text-xs text-text-dim">
                  <tr>
                    <th scope="col" className="px-2 py-1 text-start font-semibold">
                      {t("Alias")}
                    </th>
                    <th scope="col" className="px-2 py-1 text-start font-semibold">
                      {t("Command")}
                    </th>
                    <td className="w-20" />
                  </tr>
                </thead>
                <tbody>
                  {aliases.map((a) => (
                    <tr key={a.alias}>
                      <th scope="row" className="px-2 py-1 text-start font-mono font-normal">
                        {a.alias}
                      </th>
                      <td className="px-2 py-1 font-mono">{a.command}</td>
                      <td className="px-2 py-1 text-end">
                        <Button
                          aria-label={t("Remove the alias {alias}", { alias: a.alias })}
                          onClick={() => setAliases((all) => all.filter((x) => x.alias !== a.alias))}
                        >
                          {t("Remove")}
                        </Button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
          <FieldGroup legend={t("New alias")}>
            <Field label={t("Alias")} htmlFor={ids.alias}>
              <Input
                id={ids.alias}
                value={alias}
                spellCheck={false}
                aria-invalid={alias !== "" && !validAlias(alias) ? true : undefined}
                onChange={(event) => setAlias(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault();
                    add();
                  }
                }}
              />
            </Field>
            <Field label={t("Command")} htmlFor={ids.command}>
              <Combobox
                id={ids.command}
                value={command}
                onValueChange={setCommand}
                options={commandOptions}
                filter={(option, query) =>
                  (commandHaystack.get(option.value) ?? option.value).includes(query.trim().toLowerCase())
                }
                aria-invalid={command !== "" && target === undefined}
                emptyText={t("No command matches.")}
                toggleLabel={t("List")}
                // Enter adds the alias, unless it picked a suggestion (the list marks that key as handled).
                onKeyDown={(event) => {
                  if (event.key === "Enter" && !event.defaultPrevented) {
                    event.preventDefault();
                    add();
                  }
                }}
              />
            </Field>
            <div>
              <Button disabled={!canAdd} onClick={add}>
                {clash ? t("Replace alias") : t("Add alias")}
              </Button>
            </div>
          </FieldGroup>
          {notice === null ? null : (
            <p role="status" className="text-ui text-text-dim">
              {notice}
            </p>
          )}
        </TabsContent>
        <TabsContent value="builtin" className="flex min-h-0 flex-1 flex-col gap-3 pt-3">
          <Field label={t("Search")} htmlFor={ids.filter}>
            <Input
              id={ids.filter}
              value={filter}
              onChange={(event) => setFilter(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") event.preventDefault();
              }}
            />
          </Field>
          <div className="min-h-0 flex-1 overflow-auto rounded-bc border border-field-border bg-field">
            <table aria-label={t("Built-in aliases")} className="w-full border-collapse text-ui">
              <thead className="sticky top-0 bg-chrome-alt text-xs text-text-dim">
                <tr>
                  <th scope="col" className="px-2 py-1 text-start font-semibold">
                    {t("Alias")}
                  </th>
                  <th scope="col" className="px-2 py-1 text-start font-semibold">
                    {t("Command")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {builtIn.map((a) => (
                  <tr key={a.alias}>
                    <th scope="row" className="px-2 py-1 text-start font-mono font-normal">
                      {a.alias}
                    </th>
                    <td className="px-2 py-1 font-mono">{a.command}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </TabsContent>
      </Tabs>
    </DialogFrame>
  );
}
