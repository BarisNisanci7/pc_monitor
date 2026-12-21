/**
 * English dictionaries, keyed by the Turkish source text (see ../i18n.ts).
 * One file per area so they can be edited independently.
 */
import app from "./app";
import backend from "./backend";
import components from "./components";
import gamePages from "./gamePages";
import monitorPages from "./monitorPages";
import network from "./network";
import systemPages from "./systemPages";

export const EN: Record<string, string> = {
  ...backend,
  ...app,
  ...components,
  ...monitorPages,
  ...network,
  ...gamePages,
  ...systemPages,
};
