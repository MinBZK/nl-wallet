import { enableAutoUnmount, mount } from '@vue/test-utils'
import { afterEach, describe, expect, it } from 'vitest'
import RecoveryCodeRow from '../../../components/create-task/RecoveryCodeRow.vue'
import type { RecoveryCode, RecoveryCodeStatus } from '@/types/recovery-code.ts'

enableAutoUnmount(afterEach)

function mountRow(status: RecoveryCodeStatus, revokableWalletCount = 2, revokedWalletCount = 5) {
  const recoveryCode: RecoveryCode = {
    code: '8172-2837-2911-23FH',
    status,
    revokableWalletCount,
    revokedWalletCount,
  }
  return mount(RecoveryCodeRow, {
    props: { recoveryCode, actionLabel: 'Kies deze gebruiker' },
  })
}

function lines(wrapper: ReturnType<typeof mountRow>) {
  return wrapper.findAll('.item-line').map((line) => line.text())
}

describe('RecoveryCodeRow', () => {
  it('shows the allowed status and the wallet counts', () => {
    const wrapper = mountRow('allowed')

    expect(wrapper.get('.item-title').text()).toBe('8172-2837-2911-23FH')
    expect(wrapper.find('.warning').exists()).toBe(false)
    expect(lines(wrapper)).toEqual([
      'Status: Gebruiker kan worden geblokkeerd',
      'Nog in te trekken wallets: 2',
      'Al ingetrokken wallets: 5',
      'Totaal aantal wallets: 7',
    ])
  })

  it('shows only the status for a denied recovery code', () => {
    const wrapper = mountRow('denied')

    expect(wrapper.find('.warning').exists()).toBe(false)
    expect(lines(wrapper)).toEqual(['Status: Gebruiker is al geblokkeerd'])
  })

  it('shows only a warning for a not known status', () => {
    const wrapper = mountRow('notKnown', 0, 0)

    expect(wrapper.get('.warning').text()).toBe('Status: Gebruiker is niet gevonden')
    expect(lines(wrapper)).toEqual(['Status: Gebruiker is niet gevonden'])
  })

  it('emits action when its action is clicked', async () => {
    const wrapper = mountRow('allowed')

    await wrapper.get('button').trigger('click')

    expect(wrapper.emitted('action')).toHaveLength(1)
  })
})
