// @vitest-environment happy-dom
import { createApp, nextTick, ref } from "vue";
import { createI18n } from "vue-i18n";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import zhCN from "@/i18n/locales/zh-CN";

const mocks = vi.hoisted(() => ({
  readSybaseDsedit: vi.fn(),
  saveSybaseDsedit: vi.fn(),
  toast: vi.fn(),
}));

vi.mock("@/lib/backend/api", () => ({
  readSybaseDsedit: mocks.readSybaseDsedit,
  saveSybaseDsedit: mocks.saveSybaseDsedit,
}));

vi.mock("@/composables/useToast", () => ({
  useToast: () => ({ toast: mocks.toast }),
}));

vi.mock("@/components/ui/dialog", () => ({
  Dialog: {
    name: "DialogStub",
    props: ["open"],
    emits: ["update:open"],
    template: `<div v-if="open" data-dialog><slot /></div>`,
  },
  DialogContent: { name: "DialogContentStub", template: `<div><slot /></div>` },
  DialogHeader: { name: "DialogHeaderStub", template: `<div><slot /></div>` },
  DialogTitle: { name: "DialogTitleStub", template: `<h2><slot /></h2>` },
  DialogFooter: { name: "DialogFooterStub", template: `<div><slot /></div>` },
}));

vi.mock("@/components/ui/button", () => ({
  Button: {
    name: "ButtonStub",
    props: ["type", "disabled", "variant"],
    template: `<button :type="type || 'button'" :disabled="disabled"><slot /></button>`,
  },
}));

vi.mock("@/components/ui/label", () => ({
  Label: {
    name: "LabelStub",
    props: ["for"],
    template: `<label :for="$props.for"><slot /></label>`,
  },
}));

import DseditDialog from "../DseditDialog.vue";

let mounted: { host: HTMLDivElement; unmount: () => void; open: ReturnType<typeof ref<boolean>> } | null = null;

async function flush() {
  await Promise.resolve();
  await nextTick();
  await Promise.resolve();
  await nextTick();
}

async function mountDialog(initialOpen = true) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const open = ref(initialOpen);
  const app = createApp({
    components: { DseditDialog },
    setup() {
      return { open };
    },
    template: `<DseditDialog v-model:open="open" />`,
  });
  app.use(
    createI18n({
      legacy: false,
      locale: "zh-CN",
      messages: { "zh-CN": zhCN },
    }),
  );
  app.mount(host);
  mounted = { host, unmount: () => app.unmount(), open };
  await flush();
  return mounted;
}

beforeEach(() => {
  mocks.readSybaseDsedit.mockReset();
  mocks.saveSybaseDsedit.mockReset();
  mocks.toast.mockReset();
});

afterEach(() => {
  mounted?.unmount();
  mounted?.host.remove();
  mounted = null;
});

describe("DseditDialog", () => {
  it("loads current sql.ini values and renders dsedit title with inline IP and port inputs", async () => {
    mocks.readSybaseDsedit.mockResolvedValue({ host: "10.5.9.96", port: "5001" });
    const ctx = await mountDialog();

    expect(ctx.host.querySelector("h2")?.textContent?.trim()).toBe("dsedit");
    const ipInput = ctx.host.querySelector<HTMLInputElement>("#dsedit-ip");
    const portInput = ctx.host.querySelector<HTMLInputElement>("#dsedit-port");
    expect(ipInput?.value).toBe("10.5.9.96");
    expect(portInput?.value).toBe("5001");
    expect(ipInput?.getAttribute("placeholder")).toBeNull();
    expect(portInput?.getAttribute("placeholder")).toBeNull();
    expect(ctx.host.textContent).toContain("IP");
    expect(ctx.host.textContent).toContain("端口");
    expect(ctx.host.textContent).not.toContain("sql.ini");
  });

  it("validates IP and port without falling back to 5000 when port is cleared", async () => {
    mocks.readSybaseDsedit.mockResolvedValue({ host: "", port: "5000" });
    const ctx = await mountDialog();

    const ipInput = ctx.host.querySelector<HTMLInputElement>("#dsedit-ip")!;
    const portInput = ctx.host.querySelector<HTMLInputElement>("#dsedit-port")!;
    const form = ctx.host.querySelector("form")!;

    expect(portInput.value).toBe("5000");

    // Empty IP
    form.dispatchEvent(new Event("submit", { cancelable: true }));
    await flush();
    expect(mocks.saveSybaseDsedit).not.toHaveBeenCalled();
    expect(ctx.host.querySelector('[role="alert"]')?.textContent).toContain("请输入 IP");

    // IP with whitespace
    ipInput.value = "10.5.9.96 ";
    ipInput.dispatchEvent(new Event("input"));
    await flush();
    form.dispatchEvent(new Event("submit", { cancelable: true }));
    await flush();
    expect(mocks.saveSybaseDsedit).not.toHaveBeenCalled();
    expect(ctx.host.querySelector('[role="alert"]')?.textContent).toContain("逗号或空白");

    // Cleared port must fail validation instead of silently saving 5000
    ipInput.value = "10.5.9.96";
    ipInput.dispatchEvent(new Event("input"));
    portInput.value = "";
    portInput.dispatchEvent(new Event("input"));
    await flush();
    form.dispatchEvent(new Event("submit", { cancelable: true }));
    await flush();
    expect(mocks.saveSybaseDsedit).not.toHaveBeenCalled();
    expect(ctx.host.querySelector('[role="alert"]')?.textContent).toContain("1–65535");
  });

  it("saves valid IP and port, closes the dialog, and shows a toast", async () => {
    mocks.readSybaseDsedit.mockResolvedValue({ host: "", port: "5000" });
    mocks.saveSybaseDsedit.mockResolvedValue(undefined);
    const ctx = await mountDialog();

    const ipInput = ctx.host.querySelector<HTMLInputElement>("#dsedit-ip")!;
    const portInput = ctx.host.querySelector<HTMLInputElement>("#dsedit-port")!;
    ipInput.value = "10.5.9.96";
    ipInput.dispatchEvent(new Event("input"));
    portInput.value = "5002";
    portInput.dispatchEvent(new Event("input"));
    await flush();

    ctx.host.querySelector("form")!.dispatchEvent(new Event("submit", { cancelable: true }));
    await flush();

    expect(mocks.saveSybaseDsedit).toHaveBeenCalledWith("10.5.9.96", "5002");
    expect(ctx.open.value).toBe(false);
    expect(mocks.toast).toHaveBeenCalledWith("已保存 dsedit 配置");
  });

  it("keeps the dialog open and shows an inline error when saving fails", async () => {
    mocks.readSybaseDsedit.mockResolvedValue({ host: "10.5.9.96", port: "5000" });
    mocks.saveSybaseDsedit.mockRejectedValue(new Error("Access is denied"));
    const ctx = await mountDialog();

    ctx.host.querySelector("form")!.dispatchEvent(new Event("submit", { cancelable: true }));
    await flush();

    expect(ctx.open.value).toBe(true);
    expect(ctx.host.querySelector('[role="alert"]')?.textContent).toContain("Access is denied");
    expect(mocks.toast).not.toHaveBeenCalled();
  });

  it("closes without saving when cancel is clicked", async () => {
    mocks.readSybaseDsedit.mockResolvedValue({ host: "10.5.9.96", port: "5000" });
    const ctx = await mountDialog();

    const cancelButton = Array.from(ctx.host.querySelectorAll("button")).find((btn) => btn.textContent?.includes("取消"));
    cancelButton?.click();
    await flush();

    expect(ctx.open.value).toBe(false);
    expect(mocks.saveSybaseDsedit).not.toHaveBeenCalled();
  });
});
