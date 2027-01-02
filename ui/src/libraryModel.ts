import type { ProjectSummary } from "./ipc";

export type LibrarySortKey = "newest" | "oldest" | "name_asc" | "duration_desc";
export type LibraryFilterMode = "all" | "recordings" | "imported" | "missing";

export function formatLibraryDuration(durationUs: number | undefined): string {
  const totalSec = Math.max(0, Math.round((durationUs ?? 0) / 1_000_000));
  const hrs = Math.floor(totalSec / 3600);
  const mins = Math.floor((totalSec % 3600) / 60);
  const secs = totalSec % 60;
  if (hrs > 0) {
    return `${hrs}:${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
  }
  return `${mins}:${String(secs).padStart(2, "0")}`;
}

export function validateProjectRename(
  rawName: string,
  existingNames: ReadonlyArray<string>,
  currentName: string,
): string | null {
  const trimmed = rawName.trim();
  if (!trimmed) {
    return "Project name cannot be empty.";
  }
  if (/[\\/]/.test(trimmed) || trimmed.includes("..")) {
    return "Project name cannot contain path separators or '..'.";
  }
  const lowerTarget = trimmed.toLowerCase();
  const lowerCurrent = currentName.trim().toLowerCase();
  if (lowerTarget === lowerCurrent) {
    return null;
  }
  if (existingNames.some((n) => n.trim().toLowerCase() === lowerTarget)) {
    return `A project named "${trimmed}" already exists.`;
  }
  return null;
}

export function filterAndSortLibraryProjects(
  items: ReadonlyArray<ProjectSummary>,
  query: string,
  filterMode: LibraryFilterMode,
  sortKey: LibrarySortKey,
): Array<ProjectSummary> {
  const q = query.trim().toLowerCase();
  const filtered = items.filter((item) => {
    if (filterMode === "missing" && !item.recording_missing) {
      return false;
    }
    if (filterMode === "imported" && !item.imported) {
      return false;
    }
    if (
      filterMode === "recordings" &&
      (item.imported || item.recording_missing)
    ) {
      return false;
    }
    if (!q) {
      return true;
    }
    return (
      item.name.toLowerCase().includes(q) ||
      item.recording_path.toLowerCase().includes(q)
    );
  });

  const sorted = [...filtered];
  sorted.sort((a, b) => {
    switch (sortKey) {
      case "oldest":
        return (
          (a.modified_ms ?? 0) - (b.modified_ms ?? 0) ||
          a.name.localeCompare(b.name)
        );
      case "name_asc":
        return a.name.localeCompare(b.name);
      case "duration_desc":
        return (
          (b.duration_us ?? 0) - (a.duration_us ?? 0) ||
          a.name.localeCompare(b.name)
        );
      default:
        return (
          (b.modified_ms ?? 0) - (a.modified_ms ?? 0) ||
          a.name.localeCompare(b.name)
        );
    }
  });
  return sorted;
}

export function createSyntheticLibraryProjects(): Array<ProjectSummary> {
  const now = Date.now();
  return [
    {
      project_path: "synthetic://projects/rec_demo.project.json",
      recording_path: "synthetic://rec_2026-12-05_demo",
      name: "rec_2026-12-05_demo",
      edit_count: 1,
      zoom_segment_count: 1,
      modified_ms: now - 120_000,
      duration_us: 15_000_000,
      width: 2560,
      height: 1440,
      recording_missing: false,
      imported: false,
      thumbnail_url: null,
    },
    {
      project_path: "synthetic://projects/imp_launch_walkthrough.project.json",
      recording_path: "synthetic://imp_2026-12-06_launch_walkthrough",
      name: "imp_launch_walkthrough",
      edit_count: 3,
      zoom_segment_count: 2,
      modified_ms: now - 3_600_000,
      duration_us: 94_000_000,
      width: 1920,
      height: 1080,
      recording_missing: false,
      imported: true,
      thumbnail_url: null,
    },
    {
      project_path: "synthetic://projects/rec_moved_capture.project.json",
      recording_path: "synthetic://missing/rec_moved_capture",
      name: "rec_moved_capture",
      edit_count: 2,
      zoom_segment_count: 0,
      modified_ms: now - 86_400_000,
      duration_us: 42_000_000,
      width: 1920,
      height: 1080,
      recording_missing: true,
      imported: false,
      thumbnail_url: null,
    },
  ];
}
