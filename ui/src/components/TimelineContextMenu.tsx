import { For, createEffect, onCleanup } from "solid-js";
import type { TimelineContextMenuItem } from "../annotationModel";

export interface TimelineContextMenuProps {
  x: number;
  y: number;
  items: ReadonlyArray<TimelineContextMenuItem>;
  onAction: (id: string) => void;
  onClose: () => void;
}

export function TimelineContextMenu(props: TimelineContextMenuProps) {
  let menuRef: HTMLDivElement | undefined;
  let previouslyFocused: HTMLElement | null = null;

  const focusIndex = (idx: number) => {
    const buttons = menuRef?.querySelectorAll<HTMLButtonElement>(
      'button[role="menuitem"]',
    );
    if (!buttons || buttons.length === 0) {
      return;
    }
    const wrapped = (idx + buttons.length) % buttons.length;
    buttons[wrapped].focus();
  };

  createEffect(() => {
    previouslyFocused =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    queueMicrotask(() => focusIndex(0));

    const onPointerDown = (e: PointerEvent) => {
      if (menuRef && !menuRef.contains(e.target as Node)) {
        props.onClose();
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        props.onClose();
        return;
      }
      if (!menuRef?.contains(document.activeElement)) {
        return;
      }
      const buttons = Array.from(
        menuRef.querySelectorAll<HTMLButtonElement>('button[role="menuitem"]'),
      );
      const curIdx = buttons.indexOf(
        document.activeElement as HTMLButtonElement,
      );
      if (e.key === "ArrowDown") {
        e.preventDefault();
        focusIndex(curIdx + 1);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        focusIndex(curIdx - 1);
      } else if (e.key === "Home") {
        e.preventDefault();
        focusIndex(0);
      } else if (e.key === "End") {
        e.preventDefault();
        focusIndex(buttons.length - 1);
      }
    };

    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    onCleanup(() => {
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
      if (previouslyFocused?.isConnected) {
        previouslyFocused.focus();
      }
    });
  });

  const clampedLeft = () =>
    Math.max(
      8,
      Math.min(
        props.x,
        (typeof window !== "undefined" ? window.innerWidth : 1280) - 216,
      ),
    );
  const clampedTop = () =>
    Math.max(
      8,
      Math.min(
        props.y,
        (typeof window !== "undefined" ? window.innerHeight : 720) - 220,
      ),
    );

  return (
    <div
      ref={menuRef}
      role="menu"
      aria-label="Timeline actions"
      class="timeline-context-menu glass-surface"
      style={{
        left: `${clampedLeft()}px`,
        top: `${clampedTop()}px`,
      }}
      onContextMenu={(e) => e.preventDefault()}
    >
      <For each={props.items}>
        {(item) => (
          <button
            type="button"
            role="menuitem"
            class="timeline-context-menu__item"
            classList={{
              "timeline-context-menu__item--destructive": Boolean(
                item.destructive,
              ),
            }}
            onClick={() => {
              props.onAction(item.id);
              props.onClose();
            }}
          >
            {item.label}
          </button>
        )}
      </For>
    </div>
  );
}
