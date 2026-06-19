import {
  render,
  useRenderer,
  useTerminalDimensions,
  useKeyboard,
} from "@opentui/solid";
import { RGBA, TextAttributes } from "@opentui/core";
import { Command } from "commander";
import { createEffect, createSignal, For, onCleanup, onMount } from "solid-js";
import { config } from "~/config";
import { ProcManager, type ProcSpec } from "~/processes";
import { parseAnsi } from "~/ansi";
import { buildSidecarBashCmd, SIDECAR_READY_PATTERN } from "~/sidecar";

const BOLD = TextAttributes.BOLD;
const DIM = TextAttributes.DIM;
const FG = RGBA.defaultForeground();

const SIDEBAR_WIDTH = 24;
const PAD = 1;
const MAIN_PAD = 3;

function buildSpecs(): ProcSpec[] {
  const { vps, vpsUser } = config;

  // Tails a remote container's stdout/stderr over SSH. When this child is
  // killed (e.g. on quit), ssh closes the session which terminates the
  // `podman logs -f` remotely too — container itself keeps running on VPS.
  const remoteLogs = (id: string, container: string): ProcSpec => ({
    id,
    label: id,
    cmd: "ssh",
    args: [
      "-o",
      "ServerAliveInterval=30",
      "-o",
      "ServerAliveCountMax=3",
      `${vpsUser}@${vps}`,
      "podman",
      "logs",
      "-f",
      "--tail=50",
      container,
    ],
    dependsOn: "sidecar",
  });

  return [
    {
      id: "sidecar",
      label: "sidecar",
      cmd: buildSidecarBashCmd(),
      args: [],
      shell: true,
      readyPattern: SIDECAR_READY_PATTERN,
    },
    {
      id: "api",
      label: "api",
      cmd: "pnpm",
      args: ["--filter", "@multiplay/api", "dev"],
      dependsOn: "sidecar",
    },
    {
      id: "web",
      label: "web",
      cmd: "pnpm",
      args: ["--filter", "@multiplay/web", "dev"],
      dependsOn: "sidecar",
    },
    ...config.remoteServices.map((s) => remoteLogs(s.id, s.container)),
  ];
}

function osc52Copy(text: string) {
  if (!process.stdout.isTTY) return;
  const b64 = Buffer.from(text).toString("base64");
  const passthrough = process.env.TMUX || process.env.STY;
  const osc52 = `\x1b]52;c;${b64}\x07`;
  process.stdout.write(passthrough ? `\x1bPtmux;\x1b${osc52}\x1b\\` : osc52);
}

function App(props: { manager: ProcManager }) {
  const [selected, setSelected] = createSignal(0);
  const [scroll, setScroll] = createSignal(0);
  const [tick, setTick] = createSignal(0);
  // Actual terminal fg/bg hex colors. Filled in async via renderer.getPalette().
  const [palette, setPalette] = createSignal<{ fg: string; bg: string } | null>(
    null,
  );
  const dims = useTerminalDimensions();
  const renderer = useRenderer();

  onMount(() => {
    const off = props.manager.onChange(() => setTick((n) => n + 1));
    props.manager.startAll();
    // Query the terminal for its real default colors so we can invert them
    // for selection. Falls back to a high-contrast pair if the query fails.
    void renderer
      ?.getPalette?.({ timeout: 500 })
      ?.then((p: any) => {
        if (p?.defaultForeground && p?.defaultBackground) {
          setPalette({ fg: p.defaultForeground, bg: p.defaultBackground });
        }
      })
      .catch(() => {});
    onCleanup(() => off());
  });

  // Selection = inverse: bg becomes the normal fg, fg becomes the normal bg.
  const selBg = () => palette()?.fg ?? "#000000";
  const selFg = () => palette()?.bg ?? "#ffffff";

  createEffect(() => {
    selected();
    setScroll(0);
  });

  const specs = () => props.manager.specs;
  const focused = () => specs()[selected()];
  const focusedState = () => {
    tick();
    return props.manager.state.get(focused().id)!;
  };
  const visibleRows = () => Math.max(1, dims().height);

  const slice = () => {
    const logs = focusedState().logs;
    const end = Math.max(0, logs.length - scroll());
    const start = Math.max(0, end - visibleRows());
    return logs.slice(start, end);
  };

  function copySelection(): boolean {
    const sel = renderer?.getSelection?.();
    const text = sel?.getSelectedText?.();
    if (!text) return false;
    osc52Copy(text);
    renderer?.clearSelection?.();
    return true;
  }

  useKeyboard((key: any) => {
    if ((key.ctrl || key.super) && key.name === "c") {
      if (copySelection()) return;
      void quit();
      return;
    }
    if (key.name === "q") {
      void quit();
      return;
    }
    if (key.name === "down")
      setSelected((s) => Math.min(specs().length - 1, s + 1));
    if (key.name === "up") setSelected((s) => Math.max(0, s - 1));
  }, {});

  async function quit() {
    await props.manager.stopAll();
    // Release mouse-capture + alternate-screen + restore terminal state.
    // Without this, the shell after exit can't select text natively.
    renderer?.destroy?.();
    process.exit(0);
  }

  const hotkeys = [
    { key: "↑/↓", label: "select" },
    { key: "drag", label: "copy" },
    { key: "q", label: "quit" },
  ];

  return (
    <box
      flexDirection="row"
      width={dims().width}
      height={dims().height}
      onMouseUp={() => copySelection()}
    >
      <box
        flexDirection="column"
        width={SIDEBAR_WIDTH + PAD * 2}
        paddingLeft={PAD}
        paddingRight={PAD}
      >
        <For each={specs()}>
          {(spec, i) => {
            const st = () => {
              tick();
              return props.manager.state.get(spec.id)!;
            };
            const sel = () => i() === selected();
            const dead = () =>
              st().status === "exited" || st().status === "errored";
            return (
              <box flexDirection="row" onMouseDown={() => setSelected(i())}>
                <text
                  fg={FG}
                  attributes={(sel() ? BOLD : 0) | (dead() ? DIM : 0)}
                  selectable={false}
                >
                  → {spec.label}{" "}
                </text>
                <text fg={FG} attributes={DIM} selectable={false}>
                  ({st().status})
                </text>
              </box>
            );
          }}
        </For>

        <box flexGrow={1} />

        <For each={hotkeys}>
          {(h) => (
            <box flexDirection="row" justifyContent="space-between">
              <text fg={FG} attributes={BOLD | DIM} selectable={false}>
                {h.key}
              </text>
              <text fg={FG} attributes={DIM} selectable={false}>
                {" "}
                {h.label}
              </text>
            </box>
          )}
        </For>
      </box>

      <box flexDirection="column" width={1}>
        <For each={Array.from({ length: Math.max(0, dims().height) })}>
          {() => (
            <text fg={FG} attributes={DIM} selectable={false}>
              │
            </text>
          )}
        </For>
      </box>

      <box
        flexDirection="column"
        flexGrow={1}
        paddingLeft={MAIN_PAD}
        paddingRight={PAD}
      >
        <For each={slice()}>
          {(line) => (
            <text fg={FG} selectionBg={selBg()} selectionFg={selFg()}>
              {parseAnsi(line).map((seg) => (
                <span
                  style={{
                    fg: seg.fg ?? FG,
                    bg: seg.bg,
                    attributes: seg.attributes,
                  }}
                >
                  {seg.text}
                </span>
              ))}
            </text>
          )}
        </For>
      </box>
    </box>
  );
}

export function devCommand(): Command {
  return new Command("dev")
    .description("Start the local dev environment")
    .action(async () => {
      const manager = new ProcManager(buildSpecs());

      // Safety net: even if the TUI never makes it to its `quit()` path
      // (terminal closed, SIGTERM from outside, uncaught exception, etc.),
      // reap children so they don't keep ports / the sidecar bound.
      let cleaningUp = false;
      const reap = async () => {
        if (cleaningUp) return;
        cleaningUp = true;
        await manager.stopAll().catch(() => {});
      };
      for (const sig of ["SIGTERM", "SIGINT", "SIGHUP", "SIGQUIT"] as const) {
        process.on(sig, () => {
          void reap().then(() => process.exit(0));
        });
      }
      process.on("exit", () => {
        // Synchronous final attempt; can't await here, send signals only.
        for (const id of manager.specs.map((s) => s.id))
          manager.stop(id, "SIGKILL");
      });
      process.on("uncaughtException", (err) => {
        console.error("[multiplay] uncaughtException:", err);
        void reap().then(() => process.exit(1));
      });

      await render(() => <App manager={manager} />, {
        exitOnCtrlC: false,
        useMouse: true,
        useKittyKeyboard: {},
        targetFps: 30,
        // Temporarily on so render errors surface in an overlay instead of
        // silently freezing the UI. Switch back to `false` once stable.
        openConsoleOnError: true,
      });
    });
}
