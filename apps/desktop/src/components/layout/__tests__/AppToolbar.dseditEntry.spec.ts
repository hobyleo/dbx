// @vitest-environment happy-dom
import { createApp, nextTick } from "vue";
import { createPinia, setActivePinia } from "pinia";
import { createI18n } from "vue-i18n";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const runtimeMocks = vi.hoisted(() => ({
  isTauri: true,
  isWindows: true,
  isMac: false,
  dropdownItems: [] as Array<{ value: string; label: string }>,
}));

vi.mock("@/lib/backend/tauriRuntime", () => ({ isTauriRuntime: () => runtimeMocks.isTauri }));
vi.mock("@/lib/backend/platform", () => ({
  getPlatform: () => (runtimeMocks.isWindows ? "windows" : runtimeMocks.isMac ? "macos" : "linux"),
  isWindows: () => runtimeMocks.isWindows,
  isMacOS: () => runtimeMocks.isMac,
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
  emit: vi.fn(async () => undefined),
}));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getAllWebviewWindows: vi.fn(async () => []),
  WebviewWindow: { getByLabel: vi.fn(async () => null) },
}));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    label: "main",
    isMaximized: async () => false,
    isFullscreen: async () => false,
    isAlwaysOnTop: async () => false,
    setAlwaysOnTop: async () => {},
    onResized: async () => () => {},
    onFocusChanged: async () => () => {},
    minimize: async () => {},
    toggleMaximize: async () => {},
  }),
}));

vi.mock("@/components/ui/button", () => ({
  Button: { name: "ButtonStub", template: `<button><slot /></button>` },
}));
vi.mock("@/components/ui/tooltip", () => ({
  Tooltip: { name: "TooltipStub", template: `<span><slot /></span>` },
  TooltipTrigger: { name: "TooltipTriggerStub", template: `<span><slot /></span>` },
  TooltipContent: { name: "TooltipContentStub", template: `<span><slot /></span>` },
}));
vi.mock("@/components/ui/LightDropdown.vue", () => ({
  default: {
    name: "LightDropdownStub",
    props: ["items"],
    setup(props: { items?: Array<{ value: string; label: string }> }) {
      runtimeMocks.dropdownItems = props.items ?? [];
      return {};
    },
    template: `<div data-more-dropdown />`,
  },
}));
vi.mock("@/components/layout/WindowControls.vue", () => ({
  default: { name: "WindowControlsStub", template: `<div />` },
}));
vi.mock("@/components/export/ExportProgressPopover.vue", () => ({
  default: { name: "ExportProgressPopoverStub", template: `<div />` },
}));
vi.mock("@/components/layout/ToolbarUpdateIcon.vue", () => ({
  default: { name: "ToolbarUpdateIconStub", template: `<span />` },
}));

import AppToolbar from "../AppToolbar.vue";
import { useSettingsStore } from "@/stores/settingsStore";

const defaultToolbarProps = {
  isDark: false,
  themeMode: "system" as const,
  showSidebarExpand: false,
  showAiPanel: false,
  activeAiRunCount: 0,
  awaitingAiRunCount: 0,
  showHistory: false,
  showSqlLibrary: false,
  sqlLibrarySaveFeedbackId: 0,
  showSqlFilePanel: false,
  showDriverStore: false,
  showPluginCenter: false,
  showSettingsPage: false,
  checkingUpdates: false,
  hasUpdateAvailable: false,
  isDownloadingUpdate: false,
  downloadProgress: null,
  updateReadyToInstall: false,
  updateReady: false,
  agentDriverUpdateCount: 0,
  hasMcpUpdateAvailable: false,
  hasConnections: false,
  canNewQuery: false,
  hasSqlFileConnections: false,
  immediateSyncing: false,
};

let pinia: ReturnType<typeof createPinia>;
let mounted: { host: HTMLDivElement; unmount: () => void } | null = null;

function mountToolbar() {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = createApp(AppToolbar, defaultToolbarProps);
  app.use(pinia);
  app.use(
    createI18n({
      legacy: false,
      locale: "en",
      messages: { en: {} },
      missingWarn: false,
      fallbackWarn: false,
    }),
  );
  app.mount(host);
  mounted = { host, unmount: () => app.unmount() };
  return host;
}

beforeEach(() => {
  runtimeMocks.isTauri = true;
  runtimeMocks.isWindows = true;
  runtimeMocks.isMac = false;
  runtimeMocks.dropdownItems = [];
  pinia = createPinia();
  setActivePinia(pinia);
});

afterEach(() => {
  mounted?.unmount();
  mounted?.host.remove();
  mounted = null;
});

describe("AppToolbar dsedit entry", () => {
  it("shows dsedit in the more menu on Windows desktop", async () => {
    mountToolbar();
    await nextTick();
    expect(runtimeMocks.dropdownItems.some((item) => item.value === "dsedit" && item.label === "dsedit")).toBe(true);
  });

  it("hides dsedit in the web runtime", async () => {
    runtimeMocks.isTauri = false;
    mountToolbar();
    await nextTick();
    expect(runtimeMocks.dropdownItems.some((item) => item.value === "dsedit")).toBe(false);
  });

  it("hides dsedit on non-Windows desktop", async () => {
    runtimeMocks.isWindows = false;
    runtimeMocks.isMac = true;
    mountToolbar();
    await nextTick();
    expect(runtimeMocks.dropdownItems.some((item) => item.value === "dsedit")).toBe(false);
  });

  it("respects the toolbar visibility toggle", async () => {
    const settingsStore = useSettingsStore();
    settingsStore.editorSettings.toolbarItems.dsedit = false;
    mountToolbar();
    await nextTick();
    expect(runtimeMocks.dropdownItems.some((item) => item.value === "dsedit")).toBe(false);
  });
});
