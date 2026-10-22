import "@bidcad/workbench/style.css";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";
import "../src/styles/shell.css";

afterEach(() => {
  cleanup();
});
