import { describe, expect, it } from "vitest";
import {
  createSyntheticLibraryProjects,
  filterAndSortLibraryProjects,
  formatLibraryDuration,
  validateProjectRename,
} from "./libraryModel";

describe("libraryModel", () => {
  it("filters by search query and mode across recordings, imported, and missing", () => {
    const items = createSyntheticLibraryProjects();
    expect(
      filterAndSortLibraryProjects(items, "", "all", "newest"),
    ).toHaveLength(3);
    expect(
      filterAndSortLibraryProjects(items, "", "recordings", "newest").map(
        (i) => i.name,
      ),
    ).toEqual(["rec_2026-12-05_demo"]);
    expect(
      filterAndSortLibraryProjects(items, "", "imported", "newest").map(
        (i) => i.name,
      ),
    ).toEqual(["imp_launch_walkthrough"]);
    expect(
      filterAndSortLibraryProjects(items, "", "missing", "newest").map(
        (i) => i.name,
      ),
    ).toEqual(["rec_moved_capture"]);
    expect(
      filterAndSortLibraryProjects(items, "launch", "all", "newest"),
    ).toHaveLength(1);
  });

  it("sorts by newest, oldest, name, and duration", () => {
    const items = createSyntheticLibraryProjects();
    expect(
      filterAndSortLibraryProjects(items, "", "all", "newest")[0].name,
    ).toBe("rec_2026-12-05_demo");
    expect(
      filterAndSortLibraryProjects(items, "", "all", "oldest")[0].name,
    ).toBe("rec_moved_capture");
    expect(
      filterAndSortLibraryProjects(items, "", "all", "name_asc").map(
        (i) => i.name,
      ),
    ).toEqual([
      "imp_launch_walkthrough",
      "rec_2026-12-05_demo",
      "rec_moved_capture",
    ]);
    expect(
      filterAndSortLibraryProjects(items, "", "all", "duration_desc")[0].name,
    ).toBe("imp_launch_walkthrough");
  });

  it("formats durations and validates project renames", () => {
    expect(formatLibraryDuration(0)).toBe("0:00");
    expect(formatLibraryDuration(94_000_000)).toBe("1:34");
    expect(formatLibraryDuration(3_725_000_000)).toBe("1:02:05");

    const existing = ["alpha", "beta"];
    expect(validateProjectRename("", existing, "alpha")).not.toBeNull();
    expect(validateProjectRename("../bad", existing, "alpha")).not.toBeNull();
    expect(validateProjectRename("Beta", existing, "alpha")).not.toBeNull();
    expect(validateProjectRename("alpha", existing, "alpha")).toBeNull();
    expect(validateProjectRename("gamma", existing, "alpha")).toBeNull();
  });
});
