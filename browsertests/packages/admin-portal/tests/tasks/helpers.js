import { expect } from "@playwright/test"
import { AdminPortalPage } from "../../pages/adminPortalPage.js"
import { USERS } from "../../data/users.js"
import { authFile } from "../../data/auth.js"
import { test as base } from "../fixtures.js"

export const test = base.extend({
  // Every task test starts with the operator session of auth.setup.js, instead of logging in through KeyCloak.
  storageState: authFile("operator"),

  /** Tasks created in the wizard are withdrawn after the test, also when it fails. */
  adminPortal: async ({ page, operatorApi }, use) => {
    await use(new AdminPortalPage(page, (taskId) => operatorApi.withdrawAfterTest(taskId)))
  },

  /** A second browser session, with the session of the teamlead. */
  teamleadSession: async ({ browser }, use) => {
    const context = await browser.newContext({ storageState: authFile("teamlead") })
    await use(new AdminPortalPage(await context.newPage()))
    await context.close()
  },

  operatorApi: async ({ page }, use) => {
    const api = new TaskApi(page.request)
    await use(api)
    await api.withdrawOpenTasks()
  },

  creatorApi: async ({ browser }, use) => {
    const context = await browser.newContext({ storageState: authFile("creator") })
    const api = new TaskApi(context.request)
    await use(api)
    await api.withdrawOpenTasks()
    await context.close()
  },

  blockedRecoveryCode: async ({ operatorApi, creatorApi }, use) => {
    await use(await blockRecoveryCode({ operatorApi, creatorApi }))
  },

  blockedRecoveryCodes: async ({ operatorApi, creatorApi, blockedRecoveryCode }, use) => {
    await use([blockedRecoveryCode, await blockRecoveryCode({ operatorApi, creatorApi })])
  },

  reviewableTask: async ({ creatorApi, blockedRecoveryCode }, use) => {
    await use(await creatorApi.createUnblockUserTask(blockedRecoveryCode, "Reden van de aanmaker"))
  },

  operatorTask: async ({ operatorApi, blockedRecoveryCode }, use) => {
    await use(await operatorApi.createUnblockUserTask(blockedRecoveryCode, "Browsertest"))
  },
})

export class TaskApi {
  constructor(request) {
    this.request = request
    this.created = []
  }

  async get(path) {
    const response = await this.request.get(`/admin-portal${path}`)
    await expect(response).toBeOK()
    return response.json()
  }

  async post(path, data) {
    if (!this.csrfToken) {
      const response = await this.request.get("/admin-portal/api/csrf-token")
      await expect(response).toBeOK()
      this.csrfToken = (await response.json()).csrfToken
    }
    const response = await this.request.post(`/admin-portal${path}`, {
      data,
      headers: { "X-CSRF-Token": this.csrfToken },
    })
    await expect(response).toBeOK()
    return response.json()
  }

  async createTask(taskType, taskParameters, taskReason) {
    const task = await this.post("/tasks", { taskType, taskParameters, taskReason })
    this.withdrawAfterTest(task.taskId)
    return task
  }

  createUnblockUserTask(recoveryCode, taskReason) {
    return this.createTask("unblock_user", { recoveryCodes: [recoveryCode] }, taskReason)
  }

  review(taskId, verdict, reviewComment = "") {
    return this.post(`/tasks/${taskId}/review`, { verdict, reviewComment })
  }

  withdraw(taskId, withdrawalComment) {
    return this.post(`/tasks/${taskId}/withdraw`, { withdrawalComment })
  }

  withdrawAfterTest(taskId) {
    this.created.push(taskId)
  }

  async withdrawOpenTasks() {
    for (const taskId of this.created) {
      const task = await this.get(`/tasks/${taskId}`)
      if (task.status === "created") await this.withdraw(taskId, "Browsertest opruimen")
    }
  }
}

async function blockRecoveryCode({ operatorApi, creatorApi }) {
  const recoveryCode = `browsertest-${crypto.randomUUID()}`
  const task = await creatorApi.createTask("block_user", { recoveryCodes: [recoveryCode] }, "Browsertest")
  const approved = await operatorApi.review(task.taskId, "approve")
  expect(approved.executionSuccessful).toBe(true)
  return recoveryCode
}

export async function expectReviewActions(adminPortal, { visible }) {
  await expect(adminPortal.approveButton).toBeVisible({ visible })
  await expect(adminPortal.rejectButton).toBeVisible({ visible })
  await expect(adminPortal.withdrawButton).toBeHidden()
}

export function aTask(overrides = {}) {
  return {
    taskId: "01a19bb9-0000-7000-8000-000000000001",
    taskType: "unblock_user",
    taskParameters: { recoveryCodes: ["browsertest-recovery-code"] },
    status: "created",
    taskReason: "Reden van de aanmaker",
    createdAt: "2026-01-15T10:00:00Z",
    createdBy: "Co Llega",
    isOwnTask: false,
    ...overrides,
  }
}

/** A task created by the operator, who is the logged in user in most tests. */
export function ownTask(overrides = {}) {
  return aTask({ createdBy: USERS.operator.displayName, isOwnTask: true, ...overrides })
}

export async function mockTaskLists(page, lists) {
  await page.route(/\/admin-portal\/tasks\?view=/, (route) => {
    const view = new URL(route.request().url()).searchParams.get("view")
    return route.fulfill({ json: lists[view] ?? [] })
  })
  await page.route("**/admin-portal/tasks/*", (route) => {
    const task = Object.values(lists)
      .flat()
      .find(({ taskId }) => route.request().url().endsWith(taskId))
    return task ? route.fulfill({ json: task }) : route.fulfill({ status: 404, json: {} })
  })
}

export async function openTaskToReview(adminPortal, task) {
  await adminPortal.openAs(USERS.operator)
  await adminPortal.openReviewableTask(task.taskId)
  return `**/admin-portal/tasks/${task.taskId}/review`
}

/** Records the requests that would change data, to prove that cancelling does not cause any. */
export function recordWrites(page) {
  const writes = []
  page.on("request", (request) => {
    const url = request.url()
    // The wallet and recovery code lookups are a POST, but only read.
    const isLookup = /\/admin-portal\/(wallets|recovery-codes)\/check$/.test(url)
    if (request.method() !== "GET" && url.includes("/admin-portal/") && !isLookup) writes.push(url)
  })
  return writes
}

export async function openAndGoToReasonStep(adminPortal, recoveryCode) {
  await adminPortal.openAs(USERS.operator)
  await adminPortal.startUnblockUserTask(recoveryCode)
}
