import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";
import "../src/styles/app.css";

afterEach(() => {
  cleanup();
});
