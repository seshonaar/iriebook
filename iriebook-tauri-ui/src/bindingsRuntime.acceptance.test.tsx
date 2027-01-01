import { beforeEach, describe, expect, it, vi } from "vitest";

vi.unmock("./bindings");
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
  convertFileSrc: vi.fn((path: string) => `file://${path}`),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(),
  once: vi.fn(),
  emit: vi.fn(),
  emitTo: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";
import * as eventApi from "@tauri-apps/api/event";
import * as bindings from "./bindings";

const invokeMock = vi.mocked(invoke);
const listenMock = vi.mocked(eventApi.listen);
const onceMock = vi.mocked(eventApi.once);
const emitMock = vi.mocked(eventApi.emit);
const emitToMock = vi.mocked((eventApi as unknown as { emitTo: typeof vi.fn }).emitTo);

describe("Tauri Specta 2.0 generated command accessors", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("invokes the exact command with arguments and options and wraps success in the Result envelope", async () => {
    const options = { headers: { "x-acceptance": "dependency-refresh" } } as never;
    invokeMock.mockResolvedValueOnce({ title: "Synthetic" } as never);
    const session = { last_workspace: "/synthetic" } as never;

    const result = await bindings.commands.saveSession(session, options);

    expect(invokeMock).toHaveBeenCalledTimes(1);
    expect(invokeMock).toHaveBeenCalledWith("save_session", { session }, options);
    expect(result).toEqual({ status: "ok", data: { title: "Synthetic" } });

    invokeMock.mockResolvedValueOnce(null as never);
    const loaded = await bindings.commands.loadSession(options);
    expect(invokeMock).toHaveBeenLastCalledWith("load_session", undefined, options);
    expect(loaded).toEqual({ status: "ok", data: null });
  });

  it("returns the error envelope for non-Error rejections and rethrows Error rejections", async () => {
    invokeMock.mockRejectedValueOnce("plain-ipc-failure");
    const envelope = await bindings.commands.loadSession();
    expect(envelope).toEqual({ status: "error", error: "plain-ipc-failure" });

    invokeMock.mockRejectedValueOnce(new Error("typed-ipc-failure"));
    await expect(bindings.commands.loadSession()).rejects.toThrow("typed-ipc-failure");
  });
});

describe("Tauri Specta 2.0 generated event accessors", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("listens/once/emit/emitTo with the generated event name and maps event payloads", async () => {
    const payload = { type: "started", book_path: "/synthetic/book.md" } as never;
    const received: unknown[] = [];
    listenMock.mockImplementationOnce(async (name, handler) => {
      expect(name).toBe("processing-update-event");
      handler({ event: name, id: 7, payload } as never);
      return () => {};
    });

    const unlisten = await bindings.events.processingUpdateEvent.listen((event) => {
      received.push(event);
    });
    expect(typeof unlisten).toBe("function");
    expect(received).toEqual([
      { event: "processing-update-event", id: 7, payload },
    ]);

    onceMock.mockResolvedValueOnce(() => {});
    await expect(
      bindings.events.processingUpdateEvent.once(() => {})
    ).resolves.toBeTypeOf("function");
    expect(onceMock).toHaveBeenCalledWith(
      "processing-update-event",
      expect.any(Function)
    );

    await bindings.events.processingUpdateEvent.emit(payload);
    expect(emitMock).toHaveBeenCalledWith("processing-update-event", payload);

    const emitTo = (
      bindings.events.processingUpdateEvent as unknown as {
        emitTo: (target: string, payload: unknown) => Promise<void>;
      }
    ).emitTo;
    await emitTo("main", payload);
    expect(emitToMock).toHaveBeenCalledWith(
      "main",
      "processing-update-event",
      payload
    );
  });

  it("supports target-scoped listen/once/emit/emitTo and built-in Tauri events", async () => {
    const target = {
      listen: vi.fn(async () => () => {}),
      once: vi.fn(async () => () => {}),
      emit: vi.fn(async () => {}),
      emitTo: vi.fn(async () => {}),
    };
    const scoped = (
      bindings.events.bookListChangedEvent as unknown as (window: unknown) => Record<string, Function>
    )(target);
    const callback = vi.fn();
    await scoped.listen(callback);
    expect(target.listen).toHaveBeenCalledWith(
      "book-list-changed-event",
      expect.any(Function)
    );
    await scoped.once(callback);
    expect(target.once).toHaveBeenCalledWith(
      "book-list-changed-event",
      expect.any(Function)
    );
    const payload = { books: [] };
    await scoped.emit(payload);
    expect(target.emit).toHaveBeenCalledWith("book-list-changed-event", payload);
    await scoped.emitTo(target, payload);
    expect(target.emitTo).toHaveBeenCalledWith(
      target,
      "book-list-changed-event",
      payload
    );

    const builtIn = (bindings as unknown as {
      tauriEvents: Record<string, {
        listen: (callback: (event: unknown) => void) => Promise<() => void>;
      }>;
    }).tauriEvents.windowThemeChanged;
    listenMock.mockResolvedValueOnce(() => {});
    await builtIn.listen(() => {});
    expect(listenMock).toHaveBeenCalledWith("tauri://theme-changed", expect.any(Function));
  });
});
