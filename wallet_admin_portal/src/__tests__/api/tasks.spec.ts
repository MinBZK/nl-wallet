import { afterEach, describe, expect, it, vi } from 'vitest'
import router from '@/router'
import { clearCsrfToken } from '@/api/csrf.ts'
import {
  approveTask,
  createTask,
  fetchMyOpenTasks,
  fetchOpenTasks,
  fetchTaskDetail,
  fetchTaskHistory,
  rejectTask,
  withdrawTask,
} from '@/api/tasks.ts'
import { TaskActionType } from '@/types/task-action.ts'
import type { TaskResponse } from '@/types/task-response.ts'

const createdTask: TaskResponse = {
  taskId: '0190a1b2-0000-7000-8000-000000000001',
  createdAt: '2026-08-01T10:00:00Z',
  createdBy: 'Test User',
  isOwnTask: true,
  taskType: TaskActionType.RevokeWallet,
  taskParameters: { walletIds: ['w-1', 'w-2'] },
  taskReason: 'Suspicious activity',
  status: 'created',
  withdrawalComment: null,
  withdrawnAt: null,
  reviewedAt: null,
  reviewedBy: null,
  reviewComment: null,
  executedAt: null,
  executionSuccessful: null,
}

const approvedTask: TaskResponse = {
  ...createdTask,
  taskId: '0190a1b2-0000-7000-8000-000000000002',
  createdBy: 'Jane Doe',
  isOwnTask: false,
  status: 'approved',
  reviewedAt: '2026-08-02T12:00:00Z',
  reviewedBy: 'Test User',
  reviewComment: 'Looks good',
}

const withdrawnTask: TaskResponse = {
  ...createdTask,
  taskId: '0190a1b2-0000-7000-8000-000000000003',
  status: 'withdrawn',
  withdrawalComment: 'No longer needed',
  withdrawnAt: '2026-08-03T09:00:00Z',
}

const reviewableTask: TaskResponse = {
  ...createdTask,
  taskId: '0190a1b2-0000-7000-8000-000000000004',
  createdBy: 'Jane Doe',
  isOwnTask: false,
  taskType: TaskActionType.RevokeSolution,
  taskParameters: {},
}

const CSRF_TOKEN = 'csrf-token'

/**
 * Stubs successful fetches with `CSRF_TOKEN` for token requests, `lists[view] ?? []`
 * for task lists, and `other` for all remaining requests.
 */
function stubFetch(
  lists: Partial<
    Record<'open' | 'history' | 'all_completed' | 'all_open' | 'reviewable', TaskResponse[]>
  >,
  other?: TaskResponse,
) {
  const fetchMock = vi.fn<(input: string | URL | Request, init?: RequestInit) => Promise<unknown>>(
    async (input) => {
      const url = String(input)
      if (url === '/admin-portal/api/csrf-token') {
        return { status: 200, ok: true, json: async () => ({ csrfToken: CSRF_TOKEN }) }
      }
      const view = new URL(url, 'http://localhost').searchParams.get('view') as
        | keyof typeof lists
        | null
      const body = view ? (lists[view] ?? []) : other
      return { status: 200, ok: true, json: async () => body }
    },
  )
  vi.stubGlobal('fetch', fetchMock)
  return fetchMock
}

function lastRequest(fetchMock: ReturnType<typeof stubFetch>) {
  const [url, init] = fetchMock.mock.calls.at(-1) as unknown as [string, RequestInit | undefined]
  return { url, init, body: init?.body ? JSON.parse(init.body as string) : undefined }
}

afterEach(() => {
  clearCsrfToken()
  vi.unstubAllGlobals()
})

describe('tasks api', () => {
  it.each([
    { page: 'list', load: () => fetchTaskHistory('all_completed') },
    { page: 'details', load: () => fetchTaskDetail(createdTask.taskId) },
  ])('navigates to the forbidden page on a denied $page request', async ({ load }) => {
    const replace = vi.spyOn(router, 'replace').mockResolvedValue(undefined)
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 403 }))

    await expect(load()).rejects.toMatchObject({ status: 403 })
    expect(replace).toHaveBeenCalledExactlyOnceWith({ name: 'forbidden' })
    replace.mockRestore()
  })

  it('does not redirect when a 403 arrives after navigating away', async () => {
    const originalRoute = router.currentRoute.value
    const replace = vi.spyOn(router, 'replace').mockResolvedValue(undefined)
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 403 }))

    try {
      router.currentRoute.value = {
        ...originalRoute,
        name: 'open-tasks',
        path: '/tasks',
        fullPath: '/tasks',
      }
      const pending = fetchOpenTasks('reviewable')
      router.currentRoute.value = {
        ...originalRoute,
        name: 'my-open-tasks',
        path: '/my-tasks',
        fullPath: '/my-tasks',
      }

      await expect(pending).rejects.toMatchObject({ status: 403 })
      expect(replace).not.toHaveBeenCalled()
    } finally {
      router.currentRoute.value = originalRoute
      replace.mockRestore()
    }
  })

  describe('lists', () => {
    it('fetches my open tasks from the open view and maps them', async () => {
      const fetchMock = stubFetch({ open: [createdTask] })

      const tasks = await fetchMyOpenTasks()

      expect(lastRequest(fetchMock).url).toBe('/admin-portal/tasks?view=open')
      expect(tasks).toEqual([
        {
          id: createdTask.taskId,
          action: TaskActionType.RevokeWallet,
          targetSummary: "2 Wallet-ID's",
          reason: 'Suspicious activity',
          createdAt: new Date('2026-08-01T10:00:00Z'),
          createdBy: 'Test User',
          isOwnTask: true,
        },
      ])
    })

    it('fetches the tasks to review from the reviewable view', async () => {
      const fetchMock = stubFetch({ reviewable: [reviewableTask] })

      const tasks = await fetchOpenTasks('reviewable')

      expect(lastRequest(fetchMock).url).toBe('/admin-portal/tasks?view=reviewable')
      expect(tasks.map((task) => task.id)).toEqual([reviewableTask.taskId])
    })

    it('uses the singular in the target summary of a task with one wallet', async () => {
      stubFetch({ open: [{ ...createdTask, taskParameters: { walletIds: ['w-1'] } }] })

      const [task] = await fetchMyOpenTasks()

      expect(task?.targetSummary).toBe('1 Wallet-ID')
    })

    it.each([TaskActionType.BlockUser, TaskActionType.UnblockUser] as const)(
      'resolves the target summary of a %s task',
      async (taskType) => {
        stubFetch({
          reviewable: [
            { ...reviewableTask, taskType, taskParameters: { recoveryCodes: ['rc-1', 'rc-2'] } },
            { ...reviewableTask, taskType, taskParameters: { recoveryCodes: ['rc-1'] } },
          ],
        })

        const tasks = await fetchOpenTasks('reviewable')

        expect(tasks.map((task) => task.targetSummary)).toEqual(['2 gebruikers', '1 gebruiker'])
      },
    )

    it('resolves the target summary of a revoke solution task and falls back to a dash for unknown tasks', async () => {
      stubFetch({
        reviewable: [
          reviewableTask,
          { ...reviewableTask, taskType: 'unknown_task' as TaskActionType.RevokeSolution },
        ],
      })

      const tasks = await fetchOpenTasks('reviewable')

      expect(tasks.map((task) => task.targetSummary)).toEqual(['Alle wallets', '—'])
    })

    it('loads all completed tasks in completion order, including tasks completed by other users', async () => {
      const rejectedTask: TaskResponse = {
        ...approvedTask,
        taskId: 'rejected',
        status: 'rejected',
        reviewedAt: '2026-08-04T12:00:00Z',
        reviewedBy: 'Another reviewer',
      }
      const fetchMock = stubFetch({ all_completed: [approvedTask, rejectedTask, withdrawnTask] })

      const history = await fetchTaskHistory('all_completed')

      expect(fetchMock).toHaveBeenCalledTimes(1)
      expect(lastRequest(fetchMock).url).toBe('/admin-portal/tasks?view=all_completed')
      expect(history.map(({ verdict, completedBy }) => [verdict, completedBy])).toEqual([
        ['Afgewezen', 'Another reviewer'],
        ['Ingetrokken', 'Test User'],
        ['Goedgekeurd', 'Test User'],
      ])
    })

    it('fetches the history from the history view and maps status to verdict and completion details', async () => {
      const fetchMock = stubFetch({ history: [approvedTask, withdrawnTask] })

      const history = await fetchTaskHistory('history')
      // Looks entries up by id, as their order depends on creation dates.
      const entryFor = (task: TaskResponse) => history.find((entry) => entry.id === task.taskId)

      expect(lastRequest(fetchMock).url).toBe('/admin-portal/tasks?view=history')
      expect(entryFor(approvedTask)).toMatchObject({
        verdict: 'Goedgekeurd',
        result: '—',
        completedAt: new Date('2026-08-02T12:00:00Z'),
        completedBy: 'Test User',
        completionReason: 'Looks good',
      })
      expect(entryFor(withdrawnTask)).toMatchObject({
        verdict: 'Ingetrokken',
        completedAt: new Date('2026-08-03T09:00:00Z'),
        completedBy: 'Test User',
        completionReason: 'No longer needed',
      })
    })

    it('maps a rejected task, which is not executed', async () => {
      stubFetch({ history: [{ ...approvedTask, status: 'rejected' }] })

      const [entry] = await fetchTaskHistory('history')

      expect(entry).toMatchObject({ verdict: 'Afgewezen', result: '—' })
      expect(entry?.executedAt).toBeUndefined()
    })

    it('maps the execution date of an executed task', async () => {
      stubFetch({
        history: [
          { ...approvedTask, executedAt: '2026-08-02T12:01:00Z', executionSuccessful: true },
        ],
      })

      const [entry] = await fetchTaskHistory('history')

      expect(entry?.executedAt).toEqual(new Date('2026-08-02T12:01:00Z'))
    })

    it('maps a successful execution to its result', async () => {
      stubFetch({
        history: [{ ...approvedTask, executionSuccessful: true }],
      })

      const [entry] = await fetchTaskHistory('history')

      expect(entry).toMatchObject({ verdict: 'Goedgekeurd', result: 'Succesvol' })
    })

    it('maps a failed execution to its result', async () => {
      stubFetch({
        history: [{ ...approvedTask, executionSuccessful: false }],
      })

      const [entry] = await fetchTaskHistory('history')

      expect(entry).toMatchObject({ verdict: 'Goedgekeurd', result: 'Mislukt' })
    })

    it.each(['reviewable', 'all_open'] as const)(
      'loads %s by creation date, most recent first',
      async (view) => {
        const newer = { ...reviewableTask, taskId: 'newer', createdAt: '2026-08-05T10:00:00Z' }
        const fetchMock = stubFetch({ [view]: [reviewableTask, newer] })

        const tasks = await fetchOpenTasks(view)

        expect(lastRequest(fetchMock).url).toBe(`/admin-portal/tasks?view=${view}`)

        expect(tasks.map((task) => task.id)).toEqual(['newer', reviewableTask.taskId])
      },
    )

    it('sorts my open tasks by creation date, most recent first', async () => {
      const newer = { ...createdTask, taskId: 'newer', createdAt: '2026-08-05T10:00:00Z' }
      stubFetch({ open: [createdTask, newer] })

      const tasks = await fetchMyOpenTasks()

      expect(tasks.map((task) => task.id)).toEqual(['newer', createdTask.taskId])
    })

    it('sorts the history by completion date, most recent first', async () => {
      // Created after the other task, so sorting by creation date would give the opposite order.
      const completedEarlier = {
        ...approvedTask,
        taskId: 'completed-earlier',
        createdAt: '2026-08-02T11:00:00Z',
        reviewedAt: '2026-08-02T12:00:00Z',
      }
      const completedLater = {
        ...withdrawnTask,
        taskId: 'completed-later',
        createdAt: '2026-08-01T10:00:00Z',
        withdrawnAt: '2026-08-03T09:00:00Z',
      }
      stubFetch({ history: [completedEarlier, completedLater] })

      const history = await fetchTaskHistory('history')

      expect(history.map((entry) => entry.id)).toEqual(['completed-later', 'completed-earlier'])
    })

    it('rejects when the request fails', async () => {
      vi.stubGlobal(
        'fetch',
        vi.fn<() => Promise<unknown>>(async () => ({ status: 500, ok: false })),
      )

      await expect(fetchMyOpenTasks()).rejects.toThrow('500')
    })
  })

  describe('fetchTaskDetail', () => {
    it('fetches the task by id and marks it as own task when the backend says so', async () => {
      const fetchMock = stubFetch({}, createdTask)

      const detail = await fetchTaskDetail(createdTask.taskId)

      expect(lastRequest(fetchMock).url).toBe(`/admin-portal/tasks/${createdTask.taskId}`)
      expect(detail.isOwnTask).toBe(true)
      expect(detail.overview).toContainEqual({
        label: 'Aangemaakt door:',
        value: 'Test User (jij)',
      })
      expect(detail.details).toEqual([
        { label: 'Doel:', value: "2 Wallet-ID's" },
        { label: "Wallet-ID's", value: ['w-1', 'w-2'] },
        { label: 'Reden', value: 'Suspicious activity' },
      ])
      expect(detail.log).toBeUndefined()
    })

    it('does not mark a task created by someone else as own task', async () => {
      stubFetch({}, reviewableTask)

      const detail = await fetchTaskDetail(reviewableTask.taskId)

      expect(detail.isOwnTask).toBe(false)
      expect(detail.overview).toContainEqual({ label: 'Aangemaakt door:', value: 'Jane Doe' })
    })

    it('includes the log for a completed task', async () => {
      stubFetch({}, approvedTask)

      const detail = await fetchTaskDetail(approvedTask.taskId)

      expect(detail.log).toMatchObject({ verdict: 'Goedgekeurd', completedBy: 'Test User' })
    })

    it('rejects when the task is not found', async () => {
      vi.stubGlobal(
        'fetch',
        vi.fn<() => Promise<unknown>>(async () => ({ status: 404, ok: false })),
      )

      await expect(fetchTaskDetail('unknown')).rejects.toThrow('404')
    })

    it.each([TaskActionType.BlockUser, TaskActionType.UnblockUser] as const)(
      'lists the recovery codes of a %s task',
      async (taskType) => {
        stubFetch(
          {},
          { ...createdTask, taskType, taskParameters: { recoveryCodes: ['rc-1', 'rc-2'] } },
        )

        const detail = await fetchTaskDetail(createdTask.taskId)

        expect(detail.details).toEqual([
          { label: 'Doel:', value: '2 gebruikers' },
          { label: 'Herstelcodes', value: ['rc-1', 'rc-2'] },
          { label: 'Reden', value: 'Suspicious activity' },
        ])
      },
    )

    it('uses the singular for a task with one wallet', async () => {
      stubFetch({}, { ...createdTask, taskParameters: { walletIds: ['w-1'] } })

      const detail = await fetchTaskDetail(createdTask.taskId)

      expect(detail.details[0]).toEqual({ label: 'Doel:', value: '1 Wallet-ID' })
    })
  })

  describe('createTask', () => {
    it('posts the task type, wallet IDs and reason and returns the created task', async () => {
      const fetchMock = stubFetch({}, createdTask)

      const task = await createTask(
        { taskType: TaskActionType.RevokeWallet, taskParameters: { walletIds: ['w-1'] } },
        'Suspicious activity',
      )

      const { url, init, body } = lastRequest(fetchMock)
      expect(url).toBe('/admin-portal/tasks')
      expect(init?.method).toBe('POST')
      expect(body).toEqual({
        taskType: 'revoke_wallet',
        taskParameters: { walletIds: ['w-1'] },
        taskReason: 'Suspicious activity',
      })
      expect(task).toMatchObject({ id: createdTask.taskId, action: TaskActionType.RevokeWallet })
    })

    it('posts empty task parameters for tasks without parameters', async () => {
      const fetchMock = stubFetch({}, reviewableTask)

      await createTask({ taskType: TaskActionType.RevokeSolution, taskParameters: {} }, 'Because')

      expect(lastRequest(fetchMock).body).toEqual({
        taskType: 'revoke_solution',
        taskParameters: {},
        taskReason: 'Because',
      })
    })
  })

  describe('withdraw and review', () => {
    it('posts a withdrawal comment and returns the withdrawn task', async () => {
      const fetchMock = stubFetch({}, withdrawnTask)

      const task = await withdrawTask(withdrawnTask.taskId, 'No longer needed')

      const { url, init } = lastRequest(fetchMock)
      expect(url).toBe(`/admin-portal/tasks/${withdrawnTask.taskId}/withdraw`)
      expect(init?.method).toBe('POST')
      expect(JSON.parse(init?.body as string)).toEqual({ withdrawalComment: 'No longer needed' })
      expect(task).toMatchObject({ id: withdrawnTask.taskId, verdict: 'Ingetrokken' })
    })

    it('posts an approve verdict and returns the approved task', async () => {
      const fetchMock = stubFetch({}, approvedTask)

      const task = await approveTask(approvedTask.taskId)

      const { url, body } = lastRequest(fetchMock)
      expect(url).toBe(`/admin-portal/tasks/${approvedTask.taskId}/review`)
      expect(body).toEqual({ verdict: 'approve', reviewComment: '' })
      expect(task).toMatchObject({ id: approvedTask.taskId, verdict: 'Goedgekeurd' })
    })

    it('posts a reject verdict with the reason and returns the rejected task', async () => {
      const fetchMock = stubFetch({}, { ...approvedTask, status: 'rejected' })

      const task = await rejectTask(approvedTask.taskId, 'Insufficient justification')

      expect(lastRequest(fetchMock).body).toEqual({
        verdict: 'reject',
        reviewComment: 'Insufficient justification',
      })
      expect(task.verdict).toBe('Afgewezen')
    })
  })

  describe('csrf protection', () => {
    it.each([
      [
        'createTask',
        () =>
          createTask(
            { taskType: TaskActionType.RevokeWallet, taskParameters: { walletIds: ['w-1'] } },
            'Reason',
          ),
      ],
      ['withdrawTask', () => withdrawTask(createdTask.taskId, 'Reason')],
      ['approveTask', () => approveTask(createdTask.taskId)],
      ['rejectTask', () => rejectTask(createdTask.taskId, 'Reason')],
    ])('%s sends the CSRF token', async (_, mutate) => {
      const fetchMock = stubFetch({}, createdTask)

      await mutate()

      expect(fetchMock.mock.calls[0]?.[0]).toBe('/admin-portal/api/csrf-token')
      expect(lastRequest(fetchMock).init?.headers).toEqual({
        'Content-Type': 'application/json',
        'X-CSRF-Token': CSRF_TOKEN,
      })
    })

    it('does not send the CSRF token when fetching tasks', async () => {
      const fetchMock = stubFetch({ open: [createdTask] }, createdTask)

      await fetchMyOpenTasks()
      await fetchTaskDetail(createdTask.taskId)

      expect(fetchMock.mock.calls.map(([url]) => String(url))).not.toContain(
        '/admin-portal/api/csrf-token',
      )
    })
  })
})
