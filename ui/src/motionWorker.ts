import type { ZoomSegment } from "./ipc";
import { MotionCoreWasm } from "./motionCoreWasm";
import type { BakedMotionTracks, CursorBakeInput } from "./motionCoreWasm";

export interface MotionWorkerFullRequest {
  kind?: "full";
  requestId: number;
  input: CursorBakeInput;
}

export interface MotionWorkerCameraRequest {
  kind: "camera";
  requestId: number;
  zoomSegments: ReadonlyArray<ZoomSegment>;
  sourceWidth: number;
  sourceHeight: number;
  cameraOmega: number;
}

export type MotionWorkerRequest =
  | MotionWorkerFullRequest
  | MotionWorkerCameraRequest;

export interface CameraOnlyBakeResult {
  camCx: Float32Array;
  camCy: Float32Array;
  camZoom: Float32Array;
  cameraBitHashHex: string;
}

export interface MotionWorkerResponse {
  kind?: "full" | "camera";
  requestId: number;
  tracks?: BakedMotionTracks;
  camera?: CameraOnlyBakeResult;
  error?: string;
}

let wasmPromise: Promise<MotionCoreWasm> | null = null;
let cachedCursorX: Float32Array | null = null;
let cachedCursorY: Float32Array | null = null;

function getWasm(): Promise<MotionCoreWasm> {
  if (!wasmPromise) {
    wasmPromise = MotionCoreWasm.instantiate();
  }
  return wasmPromise;
}

const workerScope = self as unknown as {
  onmessage: ((event: MessageEvent<MotionWorkerRequest>) => void) | null;
  postMessage(
    message: MotionWorkerResponse,
    transfer?: Array<Transferable>,
  ): void;
};

workerScope.onmessage = (event: MessageEvent<MotionWorkerRequest>) => {
  const msg = event.data;
  void (async () => {
    try {
      const wasm = await getWasm();
      if (msg.kind === "camera") {
        if (!cachedCursorX || !cachedCursorY) {
          workerScope.postMessage({
            kind: "camera",
            requestId: msg.requestId,
            error: "no cached cursor tracks for camera-only bake",
          });
          return;
        }
        const cam = wasm.bakeCameraTracks(
          cachedCursorX,
          cachedCursorY,
          msg.zoomSegments,
          msg.sourceWidth,
          msg.sourceHeight,
          msg.cameraOmega,
        );
        const camera: CameraOnlyBakeResult = {
          camCx: cam.camCx,
          camCy: cam.camCy,
          camZoom: cam.camZoom,
          cameraBitHashHex: cam.camHashHex,
        };
        workerScope.postMessage(
          { kind: "camera", requestId: msg.requestId, camera },
          [cam.camCx.buffer, cam.camCy.buffer, cam.camZoom.buffer],
        );
        return;
      }

      const tracks = wasm.bakeCursorMotion(msg.input);
      // Keep a copy of cursorX/cursorY in worker memory for instant camera-only re-bakes
      cachedCursorX = tracks.cursorX.slice();
      cachedCursorY = tracks.cursorY.slice();
      const transfer: Array<Transferable> = [
        tracks.cursorX.buffer,
        tracks.cursorY.buffer,
        tracks.cursorAlpha.buffer,
        tracks.cursorScale.buffer,
        tracks.camCx.buffer,
        tracks.camCy.buffer,
        tracks.camZoom.buffer,
        tracks.rippleProgress.buffer,
        tracks.rippleAlpha.buffer,
        tracks.rippleX.buffer,
        tracks.rippleY.buffer,
        tracks.cursorSwayRad.buffer,
        tracks.cursorVelX.buffer,
        tracks.cursorVelY.buffer,
      ];
      workerScope.postMessage(
        { kind: "full", requestId: msg.requestId, tracks },
        transfer,
      );
    } catch (error) {
      workerScope.postMessage({
        kind: msg.kind ?? "full",
        requestId: msg.requestId,
        error: error instanceof Error ? error.message : String(error),
      });
    }
  })();
};
