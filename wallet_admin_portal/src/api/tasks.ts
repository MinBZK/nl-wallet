import type { Task } from '@/types/task.ts'
import type { TaskDetail } from '@/types/task-detail.ts'
import type { TaskHistoryEntry } from '@/types/task-history-entry.ts'
import type { TaskPayload } from '@/types/task-payload.ts'
import type { TaskResponse, TaskStatus } from '@/types/task-response.ts'
import { TASK_ACTION_INFO } from '@/types/task-action.ts'
import { dateTimeFormatter } from '@/utils/dateFormatters.ts'
import { formatCreatedBy } from '@/utils/taskFormatters.ts'
import { taskPayloadRows, taskTargetSummary } from '@/utils/taskPayloadRows.ts'
import { postJsonWithCsrfToken } from '@/api/csrf.ts'
import { requestPageData } from '@/api/request.ts'

/**
 * `history` lists completed tasks the current user created or reviewed.
 * `all_completed` lists everyone's completed tasks and requires `show_all_tasks`.
 */
type TaskHistoryView = 'history' | 'all_completed'
export type OpenTasksViewKind = 'reviewable' | 'all_open'
type TaskListView = 'open' | OpenTasksViewKind | TaskHistoryView

const VERDICT_BY_STATUS: Record<TaskStatus, string> = {
  created: '—',
  approved: 'Goedgekeurd',
  rejected: 'Afgewezen',
  withdrawn: 'Ingetrokken',
}

function toTask(response: TaskResponse): Task {
  return {
    id: response.taskId,
    action: response.taskType,
    targetSummary: taskTargetSummary(response) ?? '—',
    reason: response.taskReason,
    createdAt: new Date(response.createdAt),
    createdBy: response.createdBy,
    isOwnTask: response.isOwnTask,
  }
}

/** Resolves the result of a task. */
function resolveResult(response: TaskResponse): string {
  if (response.executionSuccessful === null) return '—'
  return response.executionSuccessful ? 'Succesvol' : 'Mislukt'
}

function toHistoryEntry(response: TaskResponse): TaskHistoryEntry {
  const withdrawn = response.status === 'withdrawn'
  return {
    ...toTask(response),
    verdict: VERDICT_BY_STATUS[response.status],
    result: resolveResult(response),
    executedAt: response.executedAt ? new Date(response.executedAt) : undefined,
    completedAt: new Date(
      (withdrawn ? response.withdrawnAt : response.reviewedAt) ?? response.createdAt,
    ),
    // The backend only allows the creator to withdraw a task.
    completedBy: (withdrawn ? response.createdBy : response.reviewedBy) ?? '—',
    completionReason:
      (withdrawn ? response.withdrawalComment : response.reviewComment) || undefined,
  }
}

/** Orders [items] by the date [dateOf] returns, most recent first; sorts in place. */
function sortNewestFirst<T>(items: T[], dateOf: (item: T) => Date): T[] {
  return items.sort((a, b) => dateOf(b).getTime() - dateOf(a).getTime())
}

function fetchTasks(view: TaskListView): Promise<TaskResponse[]> {
  return requestPageData<TaskResponse[]>(`/tasks?view=${view}`)
}

/** Creates a task for [payload] with [reason]; the creator is the logged in user. */
export async function createTask(payload: TaskPayload, reason: string): Promise<Task> {
  return toTask(
    await postJsonWithCsrfToken<TaskResponse>('/tasks', { ...payload, taskReason: reason }),
  )
}

/** Returns the requested open tasks, most recently created first. */
export async function fetchOpenTasks(view: OpenTasksViewKind): Promise<Task[]> {
  const tasks = (await fetchTasks(view)).map(toTask)
  return sortNewestFirst(tasks, (task) => task.createdAt)
}

/**
 * Backs the "Door mij aangemaakt" grid.
 * Returns open tasks created by the logged in user that are still awaiting review by someone else,
 * most recently created first.
 */
export async function fetchMyOpenTasks(): Promise<Task[]> {
  const tasks = (await fetchTasks('open')).map(toTask)
  return sortNewestFirst(tasks, (task) => task.createdAt)
}

/**
 * Backs the "Taakgeschiedenis" grid.
 * Returns completed tasks from the requested history view, most recently completed first.
 */
export async function fetchTaskHistory(view: TaskHistoryView): Promise<TaskHistoryEntry[]> {
  const entries = (await fetchTasks(view)).map(toHistoryEntry)
  return sortNewestFirst(entries, (entry) => entry.completedAt)
}

/**
 * Backs the task details page.
 * Throws if the task does not exist or the logged in user is not allowed to see it.
 */
export async function fetchTaskDetail(id: string): Promise<TaskDetail> {
  const task = await requestPageData<TaskResponse>(`/tasks/${encodeURIComponent(id)}`)

  const { summaryRows, selectionRows } = taskPayloadRows(task)

  return {
    id,
    action: task.taskType,
    overview: [
      { label: 'Actie', value: TASK_ACTION_INFO[task.taskType].title },
      { label: 'Aangemaakt op:', value: dateTimeFormatter.format(new Date(task.createdAt)) },
      { label: 'Aangemaakt door:', value: formatCreatedBy(toTask(task)) },
    ],
    details: [...summaryRows, ...selectionRows, { label: 'Reden', value: task.taskReason }],
    consequences: TASK_ACTION_INFO[task.taskType].consequences,
    isOwnTask: task.isOwnTask,
    log: task.status === 'created' ? undefined : toHistoryEntry(task),
  }
}

/** Withdraws the task with [id] for [reason], which is only allowed for the creator while the task is still open. */
export async function withdrawTask(id: string, reason: string): Promise<TaskHistoryEntry> {
  return toHistoryEntry(
    await postJsonWithCsrfToken<TaskResponse>(`/tasks/${encodeURIComponent(id)}/withdraw`, {
      withdrawalComment: reason,
    }),
  )
}

/** Approves the task with [id] and returns it; the backend does not allow reviewing your own task. */
export async function approveTask(id: string): Promise<TaskHistoryEntry> {
  return toHistoryEntry(
    await postJsonWithCsrfToken<TaskResponse>(`/tasks/${encodeURIComponent(id)}/review`, {
      verdict: 'approve',
      reviewComment: '',
    }),
  )
}

/** Rejects the task with [id] for [reason] and returns it; the backend does not allow reviewing your own task. */
export async function rejectTask(id: string, reason: string): Promise<TaskHistoryEntry> {
  return toHistoryEntry(
    await postJsonWithCsrfToken<TaskResponse>(`/tasks/${encodeURIComponent(id)}/review`, {
      verdict: 'reject',
      reviewComment: reason,
    }),
  )
}
