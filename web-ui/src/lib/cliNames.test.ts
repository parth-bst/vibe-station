import { describe, expect, it } from "vitest";
import { cliDisplayName } from "./cliNames";

describe("cliDisplayName", () => {
  it("names every harness", () => {
    expect(
<<<<<<< HEAD
      ["claude", "cursor", "opencode", "agy", "codex", "pi", "omp", "muse", "grok"].map(cliDisplayName),
    ).toEqual([
      "Claude",
      "Cursor",
      "OpenCode",
      "Antigravity",
      "Codex",
      "Pi",
      "oh-my-pi",
      "Muse Code",
      "Grok Build",
    ]);
>>>>>>> 746a8983 (feat(ui): present Grok Build in agent and limits views)
  });
  it("passes unknown ids through", () => {
    expect(cliDisplayName("mystery")).toBe("mystery");
  });
});
