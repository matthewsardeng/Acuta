import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import type { ProjectSummary, RecordingFolderSummary } from "../ipc";
import {
  filterAndSortLibraryProjects,
  formatLibraryDuration,
  validateProjectRename,
} from "../libraryModel";
import type { LibraryFilterMode, LibrarySortKey } from "../libraryModel";

export interface ProjectLibraryModalProps {
  open: boolean;
  items: ReadonlyArray<ProjectSummary>;
  recordings: ReadonlyArray<RecordingFolderSummary>;
  activeProjectPath: string | null;
  busy: boolean;
  notice: string | null;
  onClose: () => void;
  onRefresh: () => Promise<void>;
  onOpenItem: (item: ProjectSummary) => Promise<void>;
  onDuplicate: (item: ProjectSummary) => Promise<void>;
  onRename: (item: ProjectSummary, newName: string) => Promise<void>;
  onDelete: (item: ProjectSummary) => Promise<void>;
  onRelink: (item: ProjectSummary, recordingFolder: string) => Promise<void>;
  onImportFile: (file: File) => Promise<void>;
  onImportPath: (sourcePath: string) => Promise<void>;
}

const FILTER_MODES: ReadonlyArray<{ id: LibraryFilterMode; label: string }> = [
  { id: "all", label: "All" },
  { id: "recordings", label: "Recordings" },
  { id: "imported", label: "Imported" },
  { id: "missing", label: "Missing" },
];

export function ProjectLibraryModal(props: ProjectLibraryModalProps) {
  const [query, setQuery] = createSignal("");
  const [filterMode, setFilterMode] = createSignal<LibraryFilterMode>("all");
  const [sortKey, setSortKey] = createSignal<LibrarySortKey>("newest");
  const [showPathImport, setShowPathImport] = createSignal(false);
  const [importPathValue, setImportPathValue] = createSignal("");
  const [renamingKey, setRenamingKey] = createSignal<string | null>(null);
  const [renameDraft, setRenameDraft] = createSignal("");
  const [renameError, setRenameError] = createSignal<string | null>(null);
  const [relinkingKey, setRelinkingKey] = createSignal<string | null>(null);
  const [relinkPathDraft, setRelinkPathDraft] = createSignal("");
  const [confirmDeleteKey, setConfirmDeleteKey] = createSignal<string | null>(
    null,
  );
  let fileInputRef: HTMLInputElement | undefined;

  const itemKey = (item: ProjectSummary) =>
    item.project_path || item.recording_path;

  const filteredItems = createMemo(() =>
    filterAndSortLibraryProjects(props.items, query(), filterMode(), sortKey()),
  );

  const existingNames = createMemo(() => props.items.map((i) => i.name));

  createEffect(() => {
    if (!props.open) {
      setRenamingKey(null);
      setRelinkingKey(null);
      setConfirmDeleteKey(null);
      setRenameError(null);
      return;
    }
    const onKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") {
        ev.preventDefault();
        if (renamingKey()) {
          setRenamingKey(null);
          setRenameError(null);
        } else if (relinkingKey()) {
          setRelinkingKey(null);
        } else if (confirmDeleteKey()) {
          setConfirmDeleteKey(null);
        } else {
          props.onClose();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  const submitRename = async (item: ProjectSummary) => {
    const err = validateProjectRename(
      renameDraft(),
      existingNames(),
      item.name,
    );
    if (err) {
      setRenameError(err);
      return;
    }
    setRenameError(null);
    await props.onRename(item, renameDraft().trim());
    setRenamingKey(null);
  };

  return (
    <Show when={props.open}>
      <div
        class="library-backdrop"
        onClick={(e) => {
          if (e.target === e.currentTarget) {
            props.onClose();
          }
        }}
      >
        <div
          class="library-modal glass-surface"
          role="dialog"
          aria-modal="true"
          aria-label="Project Library"
        >
          <header class="library-header">
            <div class="library-header__left">
              <h2 class="library-title">Project Library</h2>
              <span class="library-count tabular-nums">
                {filteredItems().length} of {props.items.length}
              </span>
            </div>
            <div class="library-header__actions">
              <button
                type="button"
                class="bar-chip"
                disabled={props.busy}
                onClick={() => fileInputRef?.click()}
              >
                Import Video
              </button>
              <button
                type="button"
                class="bar-chip"
                aria-pressed={showPathImport()}
                disabled={props.busy}
                onClick={() => setShowPathImport((v) => !v)}
              >
                Import Path
              </button>
              <button
                type="button"
                class="bar-chip"
                disabled={props.busy}
                onClick={() => void props.onRefresh()}
              >
                Refresh
              </button>
              <button
                type="button"
                class="bar-chip"
                onClick={() => props.onClose()}
              >
                Close
              </button>
              <input
                ref={fileInputRef}
                type="file"
                accept=".mp4,.mov,.m4v,.mkv,.webm,video/mp4,video/quicktime,video/webm"
                class="hidden-file-input"
                onChange={(e) => {
                  const file = e.currentTarget.files?.[0];
                  if (file) {
                    void props.onImportFile(file);
                  }
                  e.currentTarget.value = "";
                }}
              />
            </div>
          </header>

          <Show when={showPathImport()}>
            <div class="library-path-bar">
              <input
                type="text"
                class="library-input"
                placeholder="/path/to/recording.mp4 or .mov"
                aria-label="External video file path"
                value={importPathValue()}
                onInput={(e) => setImportPathValue(e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && importPathValue().trim()) {
                    void props.onImportPath(importPathValue().trim());
                  }
                }}
              />
              <button
                type="button"
                class="bar-chip"
                disabled={props.busy || !importPathValue().trim()}
                onClick={() => {
                  const path = importPathValue().trim();
                  if (path) {
                    void props.onImportPath(path);
                  }
                }}
              >
                Import
              </button>
            </div>
          </Show>

          <div class="library-controls">
            <input
              type="search"
              class="library-search"
              placeholder="Search projects or paths..."
              aria-label="Search projects"
              value={query()}
              onInput={(e) => setQuery(e.currentTarget.value)}
            />
            <fieldset
              class="settings-segment"
              aria-label="Filter library projects"
            >
              <For each={FILTER_MODES}>
                {(mode) => (
                  <button
                    type="button"
                    class="settings-segment__btn"
                    aria-pressed={filterMode() === mode.id}
                    onClick={() => setFilterMode(mode.id)}
                  >
                    {mode.label}
                  </button>
                )}
              </For>
            </fieldset>
            <select
              class="library-sort"
              aria-label="Sort projects"
              value={sortKey()}
              onChange={(e) =>
                setSortKey(e.currentTarget.value as LibrarySortKey)
              }
            >
              <option value="newest">Newest</option>
              <option value="oldest">Oldest</option>
              <option value="name_asc">Name (A-Z)</option>
              <option value="duration_desc">Longest</option>
            </select>
          </div>

          <Show when={props.notice}>
            {(msg) => <p class="library-notice">{msg()}</p>}
          </Show>

          <div class="library-body">
            <Show
              when={filteredItems().length > 0}
              fallback={
                <div class="library-empty">
                  <p>No matching projects found.</p>
                </div>
              }
            >
              <div class="library-grid" role="list" aria-label="Projects">
                <For each={filteredItems()}>
                  {(item) => {
                    const key = () => itemKey(item);
                    const isActive = () =>
                      Boolean(
                        item.project_path &&
                          props.activeProjectPath === item.project_path,
                      );
                    const hasProjectFile = () => Boolean(item.project_path);

                    return (
                      <article
                        class="library-card"
                        classList={{
                          "library-card--active": isActive(),
                          "library-card--missing": Boolean(
                            item.recording_missing,
                          ),
                        }}
                        role="listitem"
                      >
                        <button
                          type="button"
                          class="library-card__thumb"
                          disabled={Boolean(item.recording_missing)}
                          aria-label={`Open ${item.name}`}
                          onClick={() => void props.onOpenItem(item)}
                        >
                          <Show
                            when={item.thumbnail_url}
                            fallback={
                              <div class="library-card__thumb-placeholder tabular-nums">
                                <span>
                                  {item.recording_missing
                                    ? "Missing"
                                    : item.width && item.height
                                      ? `${item.width}x${item.height}`
                                      : "Video"}
                                </span>
                                <span>
                                  {formatLibraryDuration(item.duration_us)}
                                </span>
                              </div>
                            }
                          >
                            {(url) => (
                              <img
                                src={url()}
                                alt={`Thumbnail for ${item.name}`}
                                class="library-card__thumb-img"
                              />
                            )}
                          </Show>
                        </button>

                        <div class="library-card__content">
                          <Show
                            when={renamingKey() === key()}
                            fallback={
                              <div class="library-card__title-row">
                                <h3 class="library-card__title">{item.name}</h3>
                                <Show when={item.imported}>
                                  <span class="library-tag">Imported</span>
                                </Show>
                                <Show when={item.recording_missing}>
                                  <span class="library-tag library-tag--warn">
                                    Missing
                                  </span>
                                </Show>
                              </div>
                            }
                          >
                            <div class="library-inline-form">
                              <input
                                type="text"
                                class="library-input"
                                value={renameDraft()}
                                aria-label={`Rename ${item.name}`}
                                onInput={(e) => {
                                  setRenameDraft(e.currentTarget.value);
                                  setRenameError(null);
                                }}
                                onKeyDown={(e) => {
                                  if (e.key === "Enter") {
                                    void submitRename(item);
                                  }
                                }}
                              />
                              <button
                                type="button"
                                class="bar-chip"
                                onClick={() => void submitRename(item)}
                              >
                                Save
                              </button>
                              <button
                                type="button"
                                class="bar-chip"
                                onClick={() => {
                                  setRenamingKey(null);
                                  setRenameError(null);
                                }}
                              >
                                Cancel
                              </button>
                            </div>
                            <Show when={renameError()}>
                              {(err) => (
                                <p class="library-inline-error">{err()}</p>
                              )}
                            </Show>
                          </Show>

                          <p class="library-card__meta tabular-nums">
                            {item.width && item.height
                              ? `${item.width}x${item.height}`
                              : "Unknown"}
                            {" · "}
                            {formatLibraryDuration(item.duration_us)}
                            {" · "}
                            {item.edit_count} cuts
                            {" · "}
                            {item.zoom_segment_count} zooms
                          </p>

                          <Show when={relinkingKey() === key()}>
                            <div class="library-relink-panel">
                              <Show when={props.recordings.length > 0}>
                                <select
                                  class="library-sort"
                                  aria-label="Choose recording folder to relink"
                                  value={relinkPathDraft()}
                                  onChange={(e) =>
                                    setRelinkPathDraft(e.currentTarget.value)
                                  }
                                >
                                  <option value="">
                                    Select recording folder...
                                  </option>
                                  <For each={props.recordings}>
                                    {(rec) => (
                                      <option value={rec.folder}>
                                        {rec.name} ({rec.width}x{rec.height})
                                      </option>
                                    )}
                                  </For>
                                </select>
                              </Show>
                              <input
                                type="text"
                                class="library-input"
                                placeholder="Or paste recording folder path"
                                value={relinkPathDraft()}
                                onInput={(e) =>
                                  setRelinkPathDraft(e.currentTarget.value)
                                }
                              />
                              <div class="library-inline-form">
                                <button
                                  type="button"
                                  class="bar-chip"
                                  disabled={!relinkPathDraft().trim()}
                                  onClick={() => {
                                    const folder = relinkPathDraft().trim();
                                    if (folder) {
                                      void props
                                        .onRelink(item, folder)
                                        .then(() => setRelinkingKey(null));
                                    }
                                  }}
                                >
                                  Relink
                                </button>
                                <button
                                  type="button"
                                  class="bar-chip"
                                  onClick={() => setRelinkingKey(null)}
                                >
                                  Cancel
                                </button>
                              </div>
                            </div>
                          </Show>

                          <div class="library-card__actions">
                            <Show
                              when={!item.recording_missing}
                              fallback={
                                <button
                                  type="button"
                                  class="bar-chip"
                                  disabled={!hasProjectFile()}
                                  onClick={() => {
                                    setRelinkPathDraft(
                                      props.recordings[0]?.folder ?? "",
                                    );
                                    setRelinkingKey(key());
                                  }}
                                >
                                  Relink
                                </button>
                              }
                            >
                              <button
                                type="button"
                                class="bar-chip"
                                onClick={() => void props.onOpenItem(item)}
                              >
                                {isActive() ? "Active" : "Open"}
                              </button>
                            </Show>
                            <Show when={hasProjectFile()}>
                              <button
                                type="button"
                                class="bar-chip"
                                onClick={() => {
                                  setRenameDraft(item.name);
                                  setRenameError(null);
                                  setRenamingKey(key());
                                }}
                              >
                                Rename
                              </button>
                              <button
                                type="button"
                                class="bar-chip"
                                disabled={props.busy}
                                onClick={() => void props.onDuplicate(item)}
                              >
                                Duplicate
                              </button>
                              <Show
                                when={confirmDeleteKey() === key()}
                                fallback={
                                  <button
                                    type="button"
                                    class="bar-chip bar-chip--warn"
                                    onClick={() => setConfirmDeleteKey(key())}
                                  >
                                    Delete
                                  </button>
                                }
                              >
                                <button
                                  type="button"
                                  class="bar-chip bar-chip--warn"
                                  onClick={() => {
                                    void props.onDelete(item);
                                    setConfirmDeleteKey(null);
                                  }}
                                >
                                  Confirm
                                </button>
                              </Show>
                            </Show>
                          </div>
                        </div>
                      </article>
                    );
                  }}
                </For>
              </div>
            </Show>
          </div>
        </div>
      </div>
    </Show>
  );
}
