import { describe, it, expect, beforeEach, afterEach, vi } from 'vitest'

import { mount, type VueWrapper } from '@vue/test-utils'
import App from '../App.vue'
import router from '../router'
import { mockAuthenticatedUser } from './mockAuth'

let wrapper: VueWrapper | undefined

beforeEach(() => {
  mockAuthenticatedUser()
})

afterEach(() => {
  vi.unstubAllGlobals()
  // Unmount so a stale #page-footer-target doesn't linger.
  wrapper?.unmount()
  wrapper = undefined
})

async function mountAt(path: string) {
  await router.push(path)
  await router.isReady()
  wrapper = mount(App, { global: { plugins: [router] }, attachTo: document.body })
  return wrapper
}

describe('App', () => {
  it('mounts renders properly', async () => {
    const wrapper = await mountAt('/')
    expect(wrapper.text()).toContain('NL Wallet')
  })

  it('redirects the root route to the open tasks view', async () => {
    const wrapper = await mountAt('/')
    expect(router.currentRoute.value.name).toBe('all-open-tasks')
    expect(wrapper.text()).toContain('Alle openstaande taken')
  })

  it('renders the open tasks view without a footer', async () => {
    const wrapper = await mountAt('/all-tasks')
    expect(wrapper.text()).toContain('Alle openstaande taken')
    expect(wrapper.get('#page-footer-target').element.childNodes).toHaveLength(0)
  })

  it('opens another user’s pending task from the teamleader sidebar in read-only mode', async () => {
    const wrapper = await mountAt('/history')
    const task = {
      taskId: 'task-1',
      taskType: 'revoke_wallet',
      taskParameters: { walletIds: ['wallet-1'] },
      taskReason: 'Controle',
      createdBy: 'Jane Doe',
      createdAt: '2026-08-01T10:00:00Z',
      status: 'created',
      isOwnTask: false,
    }
    const fetch = vi.fn<typeof globalThis.fetch>(async (url) => {
      if (url === '/admin-portal/tasks?view=all_open') return Response.json([task])
      if (url === '/admin-portal/tasks/task-1') return Response.json(task)
      throw new Error(`Unexpected request: ${url}`)
    })
    vi.stubGlobal('fetch', fetch)

    await wrapper.get('nav a[href="/all-tasks"]').trigger('click')
    await vi.waitFor(() => expect(wrapper.get('tbody').text()).toContain('Jane Doe'))
    const details = wrapper.get('tbody a')
    expect(details.text()).toBe('BEKIJK\nDETAILS')
    await details.trigger('click')

    await vi.waitFor(() => expect(wrapper.get('#page-footer-target').text()).toBe('Sluiten'))
    expect(router.currentRoute.value.fullPath).toBe('/tasks/task-1')
    expect(fetch.mock.calls.map(([url]) => url)).toEqual([
      '/admin-portal/tasks?view=all_open',
      '/admin-portal/tasks/task-1',
    ])
  })

  it('renders the task history view without a footer', async () => {
    const wrapper = await mountAt('/history')
    expect(wrapper.text()).toContain('Taakgeschiedenis')
    expect(wrapper.get('#page-footer-target').element.childNodes).toHaveLength(0)
  })
})
