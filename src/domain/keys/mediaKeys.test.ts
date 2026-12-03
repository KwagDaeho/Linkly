import { describe, expect, it } from "vitest";

import { formatKeyChord } from "@/i18n/format/keys";

import { mediaKeyLabel } from "./mediaKeys";

describe("mediaKeyLabel", () => {
  it("names media keys and leaves other keys alone", () => {
    expect(mediaKeyLabel("KeyboardLightUp", "ko")).toBe("키보드 조명 증가");
    expect(mediaKeyLabel("VolumeUp", "en")).toBe("Volume Up");
    expect(mediaKeyLabel("MissionControl", "ko")).toBe("Mission Control");
    expect(mediaKeyLabel("F5", "ko")).toBeNull();
  });

  it("labels a media-key trigger", () => {
    expect(formatKeyChord(["KeyboardLightDown"], "ko")).toBe("키보드 조명 감소");
  });
});
