<script setup lang="ts">
import { drawCanvas } from "@/util/draw_qr"
import { qrcodegen } from "@/util/qrcodegen"
import { injectStrict, translationsKey } from "@/util/translations"
import { ref, watch } from "vue"

const props = defineProps<{
  ul: URL
  transactionCode?: string
}>()

const t = injectStrict(translationsKey)
const canvas = ref<HTMLCanvasElement | null>()

watch(
  [() => props.ul.toString(), canvas],
  ([text, cv]) => {
    if (cv) {
      const QRC = qrcodegen.QrCode
      const qr = QRC.encodeText(text, QRC.Ecc.LOW)
      drawCanvas(qr, cv)
    }
  },
  { immediate: true },
)
</script>

<template>
  <h2>{{ t("qr_code_title") }}</h2>
  <div v-if="transactionCode" class="transaction-code-container">
    <p>{{ t("transaction_code_label") }}</p>
    <code class="transaction-code" data-testid="transaction_code">{{ transactionCode }}</code>
  </div>
  <div class="qr" data-testid="qr">
    <canvas ref="canvas"></canvas>
    <div role="img" class="logo" aria-label='{{ t("qr_code_label") }}'></div>
  </div>
</template>
