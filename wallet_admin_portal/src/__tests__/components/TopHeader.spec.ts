import { mount } from '@vue/test-utils'
import { describe, expect, it, beforeEach, afterEach } from 'vitest'
import { Privilege } from '@/types/privilege.ts'
import TopHeader from '../../components/TopHeader.vue'
import router from '../../router'
import { mockAuthenticatedUser } from '../mockAuth'
import { usePageHeader } from '@/composables/pageHeader.ts'

beforeEach(() => {
  mockAuthenticatedUser({ displayName: 'Test User', privileges: [Privilege.BlockUser] })
})

afterEach(() => {
  usePageHeader().resetPageHeader()
})

async function mountHeader(path: string) {
  await router.push(path)
  await router.isReady()
  return mount(TopHeader, { global: { plugins: [router] } })
}

describe('TopHeader', () => {
  it('renders the title and description from the current route meta', async () => {
    const wrapper = await mountHeader('/tasks')

    expect(wrapper.get('h1').text()).toBe('Taken om te beoordelen')
    expect(wrapper.get('p').text()).toBe(
      'Je ziet alleen taken die passen bij jouw rol en rechten. Dit zijn de taken waarvoor jij nu iets moet doen.',
    )
  })

  it('updates the title and description when the route changes', async () => {
    const wrapper = await mountHeader('/tasks')

    await router.push('/history')

    expect(wrapper.get('h1').text()).toBe('Taakgeschiedenis')
    expect(wrapper.get('p').text()).toBe('Bekijk gesloten taken en het oordeel.')
  })

  it('prefers a view-set title override over the route title', async () => {
    const wrapper = await mountHeader('/tasks')
    expect(wrapper.get('h1').text()).toBe('Taken om te beoordelen')

    usePageHeader().setPageTitle('Updated title')
    await wrapper.vm.$nextTick()

    expect(wrapper.get('h1').text()).toBe('Updated title')
  })

  it('prefers a view-set description override over the route description', async () => {
    const wrapper = await mountHeader('/history')

    usePageHeader().setPageDescription('Stap 1 van 3')
    await wrapper.vm.$nextTick()

    expect(wrapper.get('p').text()).toBe('Stap 1 van 3')
  })
})
