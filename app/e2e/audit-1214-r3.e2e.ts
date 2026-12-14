// Guards for the round-3 audit of 2026-12-14 (5f2d980): the editor refuses
// another half-hip at the eave as MCP does (UX-202).
import { bar, firstArea, openEditor, selectWall } from "./editor";
import { createExample, expect, loadProject, test, waitForProject, writeOldJob } from "./fixtures";
import { cs } from "./i18n";

test.describe("round-3 audit (2026-12-14): the wall bar", () => {
  test("UX-202: a stored half-hip at the eave cannot get another pitch at the eave, as over MCP; above the eave it can", async ({ app, page, mcp }) => {
    const id = await createExample("gable", "R3 polovalba u okapu");
    // A job saved before the at-eave rule (h002): the save would refuse it now.
    const p = await loadProject(id);
    for (const i of [1, 3]) p.parts[0].edges[i].half_hip = { height: 3, pitch_deg: 50 };
    writeOldJob(id, p);
    // MCP refuses the change.
    const m = await mcp.tryCall("update_edges", { id, changes: [{ index: 1, half_hip: { height: 3, pitch_deg: 45 } }], summary: "Pitch 45." });
    expect(m.isError).toBe(true);
    expect(m.text).toContain("half_hip_below_eave");
    // So does the wall bar, with the rule's words under the field.
    await openEditor(app, "R3 polovalba u okapu");
    await firstArea(page);
    await selectWall(page, 1);
    const def = bar(page, "def.title");
    const pitch = def.getByLabel(cs("edge.halfHipPitch"));
    await pitch.fill("45");
    await pitch.press("Enter");
    const why = page.getByTestId("num-why");
    await expect(why).toBeVisible();
    await expect(why).toContainText(cs("wall.rule.half_hip_below_eave"));
    expect((await loadProject(id)).parts[0].edges[1].half_hip).toEqual({ height: 3, pitch_deg: 50 });
    // Moved above the eave, the new pitch saves.
    const height = def.getByLabel(cs("edge.halfHipHeight"));
    await height.fill("3,5");
    await height.press("Enter");
    await waitForProject(id, (j) => j.parts[0].edges[1].half_hip?.height === 3.5);
    await pitch.fill("45");
    await pitch.press("Enter");
    const after = await waitForProject(id, (j) => j.parts[0].edges[1].half_hip?.pitch_deg === 45);
    expect(after.parts[0].edges[1].half_hip).toEqual({ height: 3.5, pitch_deg: 45 });
    await app.saved();
  });
});
