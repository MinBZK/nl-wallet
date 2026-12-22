import { describe, it, expect, vi } from 'vitest'
import { mount } from '@vue/test-utils'
// Import the router first: importing it through the components below hits a circular import.
import router from '../../../router'
import AppSidebar from '../../../components/sidebar/AppSidebar.vue'
import CreateTaskModal from '@/components/tasks/modal/CreateTaskModal.vue'
import {
  loggedInUser,
  mockGetAuthState,
  mockLoggedInUser,
  mockLoggedOutUser,
} from '../../mockUseAuth'
import { Privilege } from '@/types/privilege.ts'
import { Role } from '@/types/roles.ts'

vi.mock('@/composables/authentication.ts', () => ({
  useAuth: () => ({ loggedInUser }),
  getAuthState: () => mockGetAuthState(),
}))

async function mountSidebar(path = '/') {
  await router.push(path)
  await router.isReady()
  return mount(AppSidebar, { global: { plugins: [router] } })
}

type SidebarWrapper = Awaited<ReturnType<typeof mountSidebar>>

function navItemTexts(wrapper: SidebarWrapper) {
  return wrapper.findAll('a.nav-item span').map((el) => el.text())
}

function createTaskButton(wrapper: SidebarWrapper) {
  return wrapper.find('button.nav-item')
}

describe('AppSidebar', () => {
  it('shows the open tasks and my tasks links when the user can create tasks', async () => {
    mockLoggedInUser([Privilege.RevokeWallet])
    const wrapper = await mountSidebar()

    expect(navItemTexts(wrapper)).toEqual([
      'Te beoordelen',
      'Door mij aangemaakt',
      'Taakgeschiedenis',
    ])
  })

  it('shows the open tasks link but hides my tasks for a show-all-tasks-only user', async () => {
    mockLoggedInUser([Privilege.ShowAllTasks])
    const wrapper = await mountSidebar()

    expect(navItemTexts(wrapper)).toEqual(['Alle openstaande taken', 'Taakgeschiedenis'])
  })

  it('shows both queues for users with overview and operator privileges', async () => {
    mockLoggedInUser([Privilege.ShowAllTasks, Privilege.BlockUser])
    const wrapper = await mountSidebar()
    expect(navItemTexts(wrapper)).toEqual([
      'Alle openstaande taken',
      'Te beoordelen',
      'Door mij aangemaakt',
      'Taakgeschiedenis',
    ])
  })

  it('hides both task links when the user has no relevant privileges', async () => {
    mockLoggedInUser([])
    const wrapper = await mountSidebar()

    expect(navItemTexts(wrapper)).toEqual(['Taakgeschiedenis'])
  })

  it('shows the create task button below a divider when the user can create tasks', async () => {
    mockLoggedInUser([Privilege.RevokeWallet])
    const wrapper = await mountSidebar()

    expect(wrapper.find('.divider').exists()).toBe(true)
    expect(createTaskButton(wrapper).text()).toBe('Taak aanmaken')
  })

  it('hides the create task button and divider when the user cannot create tasks', async () => {
    mockLoggedInUser([Privilege.ShowAllTasks])
    const wrapper = await mountSidebar()

    expect(wrapper.find('.divider').exists()).toBe(false)
    expect(createTaskButton(wrapper).exists()).toBe(false)
  })

  it('opens the create task modal when the create task button is clicked', async () => {
    mockLoggedInUser([Privilege.RevokeWallet])
    const wrapper = await mountSidebar()
    expect(wrapper.findComponent(CreateTaskModal).exists()).toBe(false)

    await createTaskButton(wrapper).trigger('click')

    expect(wrapper.findComponent(CreateTaskModal).exists()).toBe(true)
  })

  it('marks the create task button as selected during the create task flow', async () => {
    mockLoggedInUser([Privilege.RevokeWallet])
    const wrapper = await mountSidebar('/create-task/revoke_wallet')

    const button = createTaskButton(wrapper)
    expect(button.classes()).toContain('active')
    expect(button.attributes('aria-current')).toBe('page')
    expect(wrapper.findAll('a.nav-item.active')).toHaveLength(0)
  })

  it('reopens the create task modal from within the create task flow', async () => {
    mockLoggedInUser([Privilege.RevokeWallet])
    const wrapper = await mountSidebar('/create-task/revoke_wallet')

    await createTaskButton(wrapper).trigger('click')

    expect(wrapper.findComponent(CreateTaskModal).exists()).toBe(true)
  })

  it('leaves the create task button unselected outside the create task flow', async () => {
    mockLoggedInUser([Privilege.RevokeWallet])
    const wrapper = await mountSidebar('/tasks')

    const button = createTaskButton(wrapper)
    expect(button.classes()).not.toContain('active')
    expect(button.attributes('aria-current')).toBeUndefined()
  })

  it('falls back to an empty name and unknown role when logged-out', async () => {
    mockLoggedOutUser()
    const wrapper = await mountSidebar()

    expect(wrapper.get('.user-name').text()).toBe('')
    expect(wrapper.get('.user-role').text()).toBe(Role.Unknown)
  })

  it('passes the display name and role through to the user card', async () => {
    mockLoggedInUser([Privilege.RevokeWallet], {
      displayName: 'Willeke Liselotte',
      role: Role.Operator,
    })
    const wrapper = await mountSidebar()

    expect(wrapper.get('.user-name').text()).toBe('Willeke Liselotte')
    expect(wrapper.get('.user-role').text()).toBe(Role.Operator)
  })
})
