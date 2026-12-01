// The job list each kind of selected or placed object lives in.
import type { ItemRef } from "./items";
import type { ListName } from "./jobedits";
import type { OpeningSel } from "./openings";

export const SEL_LIST: Record<NonNullable<OpeningSel>["kind"], ListName> = { chimney: "chimneys", window: "windows", hole: "roof_openings" };
export const ITEM_LIST: Record<ItemRef["kind"], ListName> = { dormer: "dormers", chimney: "chimneys", window: "windows", hole: "roof_openings", line: "manual_lines", face: "manual_faces", tower: "towers" };
