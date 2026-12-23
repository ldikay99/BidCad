import { cleanup, configure } from "@testing-library/react";
import { afterEach } from "vitest";

// Waiting ends as soon as the thing is there; on a busy shared machine the default second is not enough.
configure({ asyncUtilTimeout: 15_000 });

afterEach(() => {
  cleanup();
});
