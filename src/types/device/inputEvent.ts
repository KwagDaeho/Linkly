import type { Action } from "../action";
import type { Activator } from "../profile/model";

export type InputEventLine = {
  tsMs: number;
  source: "os" | "hid" | string;
  kind: string;
  summary: string;
  detail: string;
  /** Physical device the input came from ("Linkly" = injected by Linkly), if known. */
  device?: string;
  /** `linkRemap` lines: what fired and the action it ran. */
  link?: InputEventLink;
};

export type InputEventLink = {
  /** `null` for a drawn gesture. */
  trigger: Activator | null;
  gesture: boolean;
  action: Action;
  longPress: boolean;
  /** Device whose own trigger fired; `null`/absent = a common trigger. */
  scope?: string | null;
};
