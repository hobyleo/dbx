<script setup lang="ts">
import { nextTick, ref, watch, type ComponentPublicInstance } from "vue";
import { useI18n } from "vue-i18n";
import { Loader2 } from "@lucide/vue";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import * as api from "@/lib/backend/api";
import { useToast } from "@/composables/useToast";
import { translateBackendError } from "@/i18n/backend-errors";

const DEFAULT_PORT = "5000";

const props = defineProps<{
  open: boolean;
}>();

const emit = defineEmits<{
  "update:open": [value: boolean];
}>();

const { t } = useI18n();
const { toast } = useToast();

const host = ref("");
const port = ref(DEFAULT_PORT);
const loading = ref(false);
const saving = ref(false);
const errorMessage = ref("");
const hostInputRef = ref<ComponentPublicInstance | null>(null);
let loadRequestId = 0;

function focusHostInput() {
  const el = hostInputRef.value?.$el;
  if (el instanceof HTMLInputElement) {
    el.focus();
  }
}

function validate(): string | null {
  if (!host.value) {
    return t("dsedit.ipRequired");
  }
  if (/[\s,]/.test(host.value)) {
    return t("dsedit.ipInvalid");
  }
  if (!/^\d+$/.test(port.value)) {
    return t("dsedit.portInvalid");
  }
  const parsedPort = Number(port.value);
  if (!Number.isInteger(parsedPort) || parsedPort < 1 || parsedPort > 65535) {
    return t("dsedit.portInvalid");
  }
  return null;
}

async function loadConfig() {
  const requestId = ++loadRequestId;
  loading.value = true;
  errorMessage.value = "";
  host.value = "";
  port.value = DEFAULT_PORT;

  try {
    const config = await api.readSybaseDsedit();
    if (requestId !== loadRequestId || !props.open) return;
    host.value = config.host;
    port.value = config.port || DEFAULT_PORT;
  } catch (error) {
    if (requestId !== loadRequestId || !props.open) return;
    errorMessage.value = t("dsedit.loadFailed", { message: translateBackendError(t, error) });
  } finally {
    if (requestId === loadRequestId) {
      loading.value = false;
      if (props.open) {
        await nextTick();
        focusHostInput();
      }
    }
  }
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      void loadConfig();
    } else {
      loadRequestId += 1;
      errorMessage.value = "";
    }
  },
  { immediate: true },
);

function handleOpenChange(nextOpen: boolean) {
  if (!nextOpen && saving.value) return;
  emit("update:open", nextOpen);
}

function handleCancel() {
  if (saving.value) return;
  emit("update:open", false);
}

async function handleSave() {
  if (loading.value || saving.value) return;
  const validationError = validate();
  if (validationError) {
    errorMessage.value = validationError;
    return;
  }

  saving.value = true;
  errorMessage.value = "";
  try {
    await api.saveSybaseDsedit(host.value, String(Number(port.value)));
    emit("update:open", false);
    toast(t("dsedit.saveSuccess"));
  } catch (error) {
    errorMessage.value = t("dsedit.saveFailed", { message: translateBackendError(t, error) });
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <Dialog :open="open" @update:open="handleOpenChange">
    <DialogContent class="sm:max-w-[400px]" @open-auto-focus.prevent="focusHostInput">
      <DialogHeader>
        <DialogTitle>dsedit</DialogTitle>
      </DialogHeader>

      <form class="space-y-4" @submit.prevent="handleSave">
        <div class="space-y-3">
          <div class="grid grid-cols-[3.5rem_minmax(0,1fr)] items-center gap-3">
            <Label for="dsedit-ip">{{ t("dsedit.ip") }}</Label>
            <Input id="dsedit-ip" ref="hostInputRef" v-model="host" class="font-mono" :disabled="loading || saving" @input="errorMessage = ''" />
          </div>

          <div class="grid grid-cols-[3.5rem_minmax(0,1fr)] items-center gap-3">
            <Label for="dsedit-port">{{ t("dsedit.port") }}</Label>
            <Input id="dsedit-port" v-model="port" inputmode="numeric" class="font-mono" :disabled="loading || saving" @input="errorMessage = ''" />
          </div>
        </div>

        <p v-if="errorMessage" role="alert" class="text-xs text-destructive break-words">
          {{ errorMessage }}
        </p>

        <DialogFooter>
          <Button type="button" variant="outline" :disabled="saving" @click="handleCancel">
            {{ t("common.cancel") }}
          </Button>
          <Button type="submit" :disabled="loading || saving">
            <Loader2 v-if="saving" class="mr-1.5 h-3.5 w-3.5 animate-spin" />
            {{ t("common.save") }}
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>
