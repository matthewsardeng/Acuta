import { For, Show, createSignal } from "solid-js";
import {
  formatCaptionsSrt,
  formatCaptionsVtt,
  parseSrtOrVtt,
  syncSegmentWordsFromText,
} from "../../captionModel";
import type {
  CaptionModelInfo,
  CaptionModelsResponse,
  CaptionPosition,
  CaptionSegment,
  CaptionSettings,
  CaptionStyle,
  OfflineTranscriptionResult,
} from "../../ipc";
import { formatTimecodeUs } from "../../telemetryDebugModel";

export interface CaptionsInspectorSectionProps {
  captions: CaptionSettings;
  modelsInfo: CaptionModelsResponse | null;
  busyAction: string | null;
  statusNote: string | null;
  onUpdate: (
    patch: Partial<CaptionSettings>,
    label: string,
    mergeKey?: string,
  ) => void;
  onAddSegment: () => void;
  onUpdateSegment: (
    id: string,
    patch: Partial<CaptionSegment>,
    label: string,
    mergeKey?: string,
  ) => void;
  onDeleteSegment: (id: string) => void;
  onCutPhrase: (seg: CaptionSegment) => void;
  onSeek: (timeUs: number) => void;
  onDownloadModel: (modelId: string) => Promise<void>;
  onTranscribe: (modelId: string) => Promise<OfflineTranscriptionResult | null>;
  onExportFile: (format: "srt" | "vtt") => Promise<void>;
  onRefreshModels: () => Promise<void>;
}

const CAPTION_STYLES: ReadonlyArray<{ id: CaptionStyle; label: string }> = [
  { id: "minimal", label: "Minimal" },
  { id: "highlight_word", label: "Highlight" },
  { id: "boxed", label: "Boxed" },
];

const CAPTION_POSITIONS: ReadonlyArray<{ id: CaptionPosition; label: string }> =
  [
    { id: "top", label: "Top" },
    { id: "center", label: "Center" },
    { id: "bottom", label: "Bottom" },
  ];

const FALLBACK_MODELS: ReadonlyArray<CaptionModelInfo> = [
  {
    id: "tiny.en",
    label: "Tiny (English)",
    size_mb: 75,
    filename: "ggml-tiny.en.bin",
    url: "",
    installed: false,
    path: null,
  },
  {
    id: "base.en",
    label: "Base (English)",
    size_mb: 142,
    filename: "ggml-base.en.bin",
    url: "",
    installed: false,
    path: null,
  },
  {
    id: "small.en",
    label: "Small (English)",
    size_mb: 466,
    filename: "ggml-small.en.bin",
    url: "",
    installed: false,
    path: null,
  },
];

export function CaptionsInspectorSection(props: CaptionsInspectorSectionProps) {
  const [importNotice, setImportNotice] = createSignal<string | null>(null);
  let fileInputRef: HTMLInputElement | undefined;

  const caps = () => props.captions;
  const models = () => props.modelsInfo?.models ?? FALLBACK_MODELS;
  const selectedModel = () =>
    models().find((m) => m.id === caps().model_id) ?? models()[0];

  const handleImportFile = async (file: File) => {
    try {
      const content = await file.text();
      const parsed = parseSrtOrVtt(content);
      if (parsed.length === 0) {
        setImportNotice("No valid caption cues found in that file.");
        return;
      }
      props.onUpdate(
        { enabled: true, segments: parsed },
        `Import ${parsed.length} captions`,
      );
      setImportNotice(`Imported ${parsed.length} cues from ${file.name}.`);
    } catch (error) {
      setImportNotice(`Import failed: ${String(error)}`);
    }
  };

  const downloadClientSide = (format: "srt" | "vtt") => {
    const content =
      format === "vtt"
        ? formatCaptionsVtt(caps().segments)
        : formatCaptionsSrt(caps().segments);
    const blob = new Blob([content], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = `captions.${format}`;
    document.body.append(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
  };

  return (
    <div class="inspector-section" data-panel="captions">
      <div class="inspector-header">
        <h2 class="inspector-section__title">Captions</h2>
      </div>
      <p class="inspector-section__note">
        On-device offline transcription with word-level burn-in and SRT/VTT
        export.
      </p>

      <label class="inspector-checkbox">
        <input
          type="checkbox"
          checked={caps().enabled}
          onChange={(e) =>
            props.onUpdate(
              { enabled: e.currentTarget.checked },
              "Toggle captions",
            )
          }
        />
        <span>Burn in captions</span>
      </label>

      <div class="inspector-field">
        <span>Style</span>
        <fieldset class="settings-segment" aria-label="Caption burn-in style">
          <For each={CAPTION_STYLES}>
            {(opt) => (
              <button
                type="button"
                class="settings-segment__btn"
                aria-pressed={caps().style === opt.id}
                onClick={() =>
                  props.onUpdate(
                    { style: opt.id },
                    `Caption style: ${opt.label}`,
                  )
                }
              >
                {opt.label}
              </button>
            )}
          </For>
        </fieldset>
      </div>

      <div class="inspector-field">
        <span>Position</span>
        <fieldset class="settings-segment" aria-label="Caption position">
          <For each={CAPTION_POSITIONS}>
            {(opt) => (
              <button
                type="button"
                class="settings-segment__btn"
                aria-pressed={caps().position === opt.id}
                onClick={() =>
                  props.onUpdate(
                    { position: opt.id },
                    `Caption position: ${opt.label}`,
                  )
                }
              >
                {opt.label}
              </button>
            )}
          </For>
        </fieldset>
      </div>

      <label class="inspector-field">
        <span class="tabular-nums">
          Font Size ({Math.round(caps().font_size_px)} px)
        </span>
        <input
          type="range"
          min={16}
          max={48}
          step={1}
          value={caps().font_size_px}
          onInput={(e) =>
            props.onUpdate(
              { font_size_px: Number(e.currentTarget.value) },
              "Caption font size",
              "captions.font",
            )
          }
        />
      </label>

      <div class="inspector-subgroup">
        <label class="inspector-field">
          <span>Offline Whisper Model</span>
          <select
            class="caption-model-select"
            value={caps().model_id}
            onChange={(e) =>
              props.onUpdate(
                { model_id: e.currentTarget.value },
                "Select caption model",
              )
            }
          >
            <For each={models()}>
              {(m) => (
                <option value={m.id}>
                  {m.label} ({m.size_mb} MB)
                  {m.installed ? " - installed" : ""}
                </option>
              )}
            </For>
          </select>
        </label>

        <div class="caption-action-row">
          <button
            type="button"
            class="bar-chip"
            disabled={
              props.busyAction !== null || Boolean(selectedModel()?.installed)
            }
            onClick={() => void props.onDownloadModel(caps().model_id)}
          >
            {props.busyAction === "download"
              ? "Downloading..."
              : selectedModel()?.installed
                ? "Model Ready"
                : "Download Model"}
          </button>
          <button
            type="button"
            class="bar-chip"
            disabled={props.busyAction !== null}
            onClick={() => void props.onTranscribe(caps().model_id)}
          >
            {props.busyAction === "transcribe"
              ? "Transcribing..."
              : "Transcribe"}
          </button>
        </div>

        <Show when={props.modelsInfo && !props.modelsInfo.whisper_cli_path}>
          <p class="inspector-section__note">
            Local whisper-cli not found; Transcribe drafts VAD speech blocks you
            can edit or replace via SRT/VTT import.
          </p>
        </Show>
        <Show when={props.statusNote}>
          {(note) => <p class="inspector-section__note">{note()}</p>}
        </Show>
      </div>

      <div class="inspector-subgroup">
        <div class="caption-action-row">
          <button
            type="button"
            class="bar-chip"
            onClick={() => fileInputRef?.click()}
          >
            Import SRT/VTT
          </button>
          <button
            type="button"
            class="bar-chip"
            disabled={caps().segments.length === 0}
            onClick={() => {
              void props.onExportFile("srt").catch(() => {
                downloadClientSide("srt");
              });
            }}
          >
            Export SRT
          </button>
          <button
            type="button"
            class="bar-chip"
            disabled={caps().segments.length === 0}
            onClick={() => {
              void props.onExportFile("vtt").catch(() => {
                downloadClientSide("vtt");
              });
            }}
          >
            Export VTT
          </button>
          <input
            ref={fileInputRef}
            type="file"
            accept=".srt,.vtt,text/vtt,text/plain"
            class="hidden-file-input"
            onChange={(e) => {
              const file = e.currentTarget.files?.[0];
              if (file) {
                void handleImportFile(file);
              }
              e.currentTarget.value = "";
            }}
          />
        </div>
        <Show when={importNotice()}>
          {(msg) => <p class="inspector-section__note">{msg()}</p>}
        </Show>
      </div>

      <div class="inspector-subgroup">
        <div class="caption-list-header">
          <span class="tabular-nums">
            Transcript ({caps().segments.length})
          </span>
          <button
            type="button"
            class="bar-chip"
            onClick={() => props.onAddSegment()}
          >
            + Add Caption
          </button>
        </div>

        <Show
          when={caps().segments.length > 0}
          fallback={
            <p class="inspector-section__note">
              No captions yet. Transcribe, import an SRT/VTT file, or add a cue.
            </p>
          }
        >
          <div
            class="caption-segment-list"
            role="list"
            aria-label="Caption transcript"
          >
            <For each={caps().segments}>
              {(seg) => (
                <div class="caption-segment-card" role="listitem">
                  <div class="caption-segment-card__head">
                    <button
                      type="button"
                      class="caption-segment-card__time tabular-nums"
                      onClick={() => props.onSeek(seg.start_us)}
                    >
                      {formatTimecodeUs(seg.start_us)} -{" "}
                      {formatTimecodeUs(seg.end_us)}
                    </button>
                    <div class="caption-segment-card__actions">
                      <button
                        type="button"
                        class="bar-chip"
                        title="Cut this phrase non-destructively from the timeline"
                        onClick={() => props.onCutPhrase(seg)}
                      >
                        Cut Phrase
                      </button>
                      <button
                        type="button"
                        class="bar-chip bar-chip--warn"
                        aria-label={`Delete caption ${seg.id}`}
                        onClick={() => props.onDeleteSegment(seg.id)}
                      >
                        Del
                      </button>
                    </div>
                  </div>

                  <textarea
                    class="caption-segment-card__text"
                    rows={2}
                    value={seg.text}
                    aria-label={`Caption text at ${formatTimecodeUs(seg.start_us)}`}
                    onInput={(e) => {
                      const nextText = e.currentTarget.value;
                      props.onUpdateSegment(
                        seg.id,
                        {
                          text: nextText,
                          words: syncSegmentWordsFromText(
                            nextText,
                            seg.start_us,
                            seg.end_us,
                          ),
                        },
                        "Edit caption text",
                        `caption.${seg.id}.text`,
                      );
                    }}
                  />

                  <Show when={seg.words.length > 0}>
                    <div class="caption-word-chips">
                      <For each={seg.words}>
                        {(word) => (
                          <button
                            type="button"
                            class="caption-word-chip"
                            onClick={() => props.onSeek(word.start_us)}
                          >
                            {word.text}
                          </button>
                        )}
                      </For>
                    </div>
                  </Show>
                </div>
              )}
            </For>
          </div>
        </Show>
      </div>
    </div>
  );
}
