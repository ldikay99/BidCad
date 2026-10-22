import { createContext, type ReactNode, useContext, useState } from "react";
import { useStore } from "zustand";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { DialogRequest } from "./model.ts";

interface DialogsState {
  current: DialogRequest | null;
}

export interface DialogsApi {
  /** Shows a dialog (replacing the one shown, if any). */
  open: (request: DialogRequest) => void;
  /** Closes the dialog that is shown. */
  close: () => void;
}

interface DialogsContextValue {
  store: StoreApi<DialogsState>;
  api: DialogsApi;
}

const DialogsContext = createContext<DialogsContextValue | null>(null);

function createDialogs(): DialogsContextValue {
  const store = createStore<DialogsState>()(() => ({ current: null }));
  return {
    store,
    api: {
      open: (request) => store.setState({ current: request }),
      close: () => store.setState({ current: null }),
    },
  };
}

/** One dialog slot per mounted workbench: menus, tools and context menus open dialogs through it. */
export function DialogsProvider({ children }: { children: ReactNode }) {
  const [value] = useState(createDialogs);
  return <DialogsContext value={value}>{children}</DialogsContext>;
}

const WITHOUT_DIALOGS: DialogsApi = { open: () => undefined, close: () => undefined };

/** Opens and closes dialogs; does nothing outside a workbench (so isolated components still render). */
export function useDialogs(): DialogsApi {
  return useContext(DialogsContext)?.api ?? WITHOUT_DIALOGS;
}

/** The dialog being shown, if any. */
export function useCurrentDialog(): DialogRequest | null {
  const value = useContext(DialogsContext);
  if (value === null) throw new Error("useCurrentDialog must be used inside <DialogsProvider>");
  return useStore(value.store, (state) => state.current);
}
