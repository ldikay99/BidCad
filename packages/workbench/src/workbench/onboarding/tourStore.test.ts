import { describe, expect, it } from "vitest";
import { STEP_COUNT } from "./steps.ts";
import { browserStorage, memoryStorage, ONBOARDING_DEFAULTS, ONBOARDING_KEY } from "./storage.ts";
import { createTourStore } from "./tourStore.ts";

describe("tour store", () => {
  it("offers the tour once per browser, never again after it was shown", () => {
    const storage = memoryStorage();
    const first = createTourStore(storage);
    first.getState().offerOnce();
    expect(first.getState().mode).toBe("offer");
    first.getState().close();
    expect(first.getState().mode).toBe("off");

    // A later visit (a new store over the same storage) is not offered again.
    const later = createTourStore(storage);
    later.getState().offerOnce();
    expect(later.getState().mode).toBe("off");
  });

  it("remembers the offer even when it is ignored and the page is reloaded", () => {
    const storage = memoryStorage();
    createTourStore(storage).getState().offerOnce();
    expect(storage.read().offered).toBe(true);
  });

  it("resumes from the step where it was closed", () => {
    const storage = memoryStorage();
    const store = createTourStore(storage);
    store.getState().start();
    store.getState().goTo(3);
    store.getState().close();
    expect(store.getState().mode).toBe("off");
    expect(storage.read().step).toBe(3);

    const reopened = createTourStore(storage);
    reopened.getState().start();
    expect(reopened.getState().mode).toBe("running");
    expect(reopened.getState().step).toBe(3);
  });

  it("starts again from the beginning on request or after finishing", () => {
    const store = createTourStore(memoryStorage());
    store.getState().start();
    store.getState().goTo(4);
    store.getState().start({ restart: true });
    expect(store.getState().step).toBe(0);

    store.getState().goTo(STEP_COUNT);
    expect(store.getState().mode).toBe("finish");
    expect(store.getState().finished).toBe(true);
    store.getState().finish();
    store.getState().start();
    expect(store.getState().step).toBe(0);
    expect(store.getState().finished).toBe(false);
  });

  it("clamps a stored step that is out of range", () => {
    const store = createTourStore(memoryStorage({ ...ONBOARDING_DEFAULTS, step: 99 }));
    expect(store.getState().step).toBe(STEP_COUNT - 1);
  });

  it("remembers that hints were dismissed", () => {
    const storage = memoryStorage();
    createTourStore(storage).getState().dismissHints();
    expect(createTourStore(storage).getState().hintsOff).toBe(true);
  });

  it("opens and closes Getting Started without touching the saved progress", () => {
    const storage = memoryStorage();
    const store = createTourStore(storage);
    store.getState().openGettingStarted();
    expect(store.getState().gettingStarted).toBe(true);
    store.getState().start();
    expect(store.getState().gettingStarted).toBe(false);
  });
});

describe("onboarding storage", () => {
  it("never throws when storage is unavailable", () => {
    // In the node test environment there is no localStorage: reading and writing must still work.
    const storage = browserStorage();
    expect(storage.read()).toEqual(ONBOARDING_DEFAULTS);
    expect(() => storage.write({ ...ONBOARDING_DEFAULTS, offered: true })).not.toThrow();
  });

  it("falls back to the defaults for damaged data", () => {
    const store = new Map<string, string>([[ONBOARDING_KEY, "{not json"]]);
    const fake = {
      getItem: (key: string) => store.get(key) ?? null,
      setItem: (key: string, value: string) => void store.set(key, value),
    };
    Object.defineProperty(globalThis, "localStorage", { value: fake, configurable: true });
    try {
      expect(browserStorage().read()).toEqual(ONBOARDING_DEFAULTS);
      store.set(ONBOARDING_KEY, JSON.stringify({ offered: true, step: -3, finished: "yes", extra: 1 }));
      expect(browserStorage().read()).toEqual({ ...ONBOARDING_DEFAULTS, offered: true });
      browserStorage().write({ ...ONBOARDING_DEFAULTS, step: 2 });
      expect(JSON.parse(store.get(ONBOARDING_KEY) ?? "{}")).toMatchObject({ step: 2 });
    } finally {
      Reflect.deleteProperty(globalThis, "localStorage");
    }
  });
});
