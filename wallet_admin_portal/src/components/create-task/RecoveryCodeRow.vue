<template>
  <ItemRow
    :title="recoveryCode.code"
    :warning="showWarning ? 'Status: Gebruiker is niet gevonden' : undefined"
    :lines="lines"
    :action-label="actionLabel"
    @action="emit('action')"
  />
</template>

<script setup lang="ts">
import { computed } from 'vue'
import ItemRow from './ItemRow.vue'
import type { RecoveryCode, RecoveryCodeStatus } from '@/types/recovery-code.ts'

const STATUS_LABELS: Record<Exclude<RecoveryCodeStatus, 'notKnown'>, string> = {
  allowed: 'Gebruiker kan worden geblokkeerd',
  denied: 'Gebruiker is al geblokkeerd',
}

const props = defineProps<{
  recoveryCode: RecoveryCode
  /** Label of the action button; the button is hidden when omitted. */
  actionLabel?: string
}>()

const emit = defineEmits<{
  action: []
}>()

const showWarning = computed(() => props.recoveryCode.status === 'notKnown')

const lines = computed(() => {
  const { status, revokableWalletCount, revokedWalletCount } = props.recoveryCode
  // A not known status is shown as the warning instead.
  if (status === 'notKnown') return []
  const statusLine = `Status: ${STATUS_LABELS[status]}`
  if (status === 'denied') return [statusLine]
  return [
    statusLine,
    `Nog in te trekken wallets: ${revokableWalletCount}`,
    `Al ingetrokken wallets: ${revokedWalletCount}`,
    `Totaal aantal wallets: ${revokableWalletCount + revokedWalletCount}`,
  ]
})
</script>
