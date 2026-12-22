import { describe, it, expect } from 'vitest'
import { mount } from '@vue/test-utils'
import TasksTable from '../../../components/tasks/TasksTable.vue'
import router from '../../../router'
import { TaskActionType } from '@/types/task-action.ts'
import type { Task } from '@/types/task.ts'
import type { TaskHistoryEntry } from '@/types/task-history-entry.ts'

const openTask: Task = {
  id: 'RW-1234567',
  action: TaskActionType.RevokeWallet,
  targetSummary: '1 Wallet',
  reason: 'Verdachte activiteit',
  createdAt: new Date('2026-08-01T10:00:00'),
  createdBy: 'Fleur Bakker',
  isOwnTask: false,
}

const historyTask: TaskHistoryEntry = {
  ...openTask,
  verdict: 'Goedgekeurd',
  result: 'Succesvol',
  completedAt: new Date('2026-08-02T11:00:00'),
  completedBy: 'Sanne de Groot',
}

async function mountTable(props: {
  variant: 'open' | 'history'
  tasks: (Task | TaskHistoryEntry)[]
  actionLabel?: string
}) {
  await router.push('/')
  await router.isReady()
  return mount(TasksTable, {
    props: { ...props, emptyTitle: 'Geen taken', emptyDescription: 'Niks gevonden' },
    global: { plugins: [router] },
  })
}

describe('TasksTable', () => {
  it('renders the open-task columns and cells for plain tasks', async () => {
    const wrapper = await mountTable({ variant: 'open', tasks: [openTask] })

    expect(wrapper.findAll('thead th').map((th) => th.text())).toEqual([
      'TAAK-ID',
      'ACTIE',
      'DOEL',
      'AANGEMAAKT OP',
      'AANGEMAAKT DOOR',
      '',
    ])
    expect(wrapper.get('thead th:last-child').attributes('aria-label')).toBe('Volgende stap')
    expect(wrapper.findAll('tbody td').map((cell) => cell.text())).toEqual([
      'RW-1234567',
      'Wallet(s) intrekken',
      '1 Wallet',
      '01-08-2026',
      'Fleur Bakker',
      'BEKIJK\nDETAILS',
    ])
  })

  it('renders a custom action label when provided', async () => {
    const wrapper = await mountTable({
      variant: 'open',
      tasks: [openTask],
      actionLabel: 'BEOORDEEL',
    })

    expect(wrapper.find('a.details').text()).toBe('BEOORDEEL')
  })

  it('renders the history columns and cells for task history entries', async () => {
    const wrapper = await mountTable({ variant: 'history', tasks: [historyTask] })

    expect(wrapper.findAll('thead th').map((th) => th.text())).toEqual([
      'TAAK-ID',
      'ACTIE',
      'DOEL',
      'OORDEEL',
      'RESULTAAT',
      'AFGEROND OP',
      'AFGEROND DOOR',
      'AANGEMAAKT DOOR',
      '',
    ])
    expect(wrapper.get('thead th:last-child').attributes('aria-label')).toBe('Volgende stap')
    expect(wrapper.findAll('tbody td').map((cell) => cell.text())).toEqual([
      'RW-1234567',
      'Wallet(s) intrekken',
      '1 Wallet',
      'Goedgekeurd',
      'Succesvol',
      '02-08-2026',
      'Sanne de Groot',
      'Fleur Bakker',
      'BEKIJK\nDETAILS',
    ])
  })

  it('marks the creator with (jij) for own tasks', async () => {
    const wrapper = await mountTable({
      variant: 'open',
      tasks: [{ ...openTask, isOwnTask: true }, openTask],
    })

    const headers = wrapper.findAll('thead th').map((th) => th.text())
    const creatorColumn = headers.indexOf('AANGEMAAKT DOOR')
    const creators = wrapper
      .findAll('tbody tr')
      .map((row) => row.findAll('td')[creatorColumn]?.text())

    expect(creators).toEqual(['Fleur Bakker (jij)', 'Fleur Bakker'])
  })

  it('makes the scrollable table container keyboard focusable', async () => {
    const wrapper = await mountTable({ variant: 'open', tasks: [openTask] })

    const region = wrapper.get('.table-wrap')

    expect(region.attributes('tabindex')).toBe('0')
    expect(region.element.tagName).toBe('SECTION')
    expect(region.attributes('aria-label')).toBeTruthy()
  })
})
