import router from '@/router'

const BASE_PATH = '/admin-portal'

export const HTTP_UNAUTHORIZED = 401
export const HTTP_FORBIDDEN = 403
export const HTTP_NOT_FOUND = 404

/** Thrown on a non-OK response, carrying the HTTP [status] so callers can handle specific codes. */
export class HttpError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message)
    this.name = 'HttpError'
  }
}

/** Thrown on 401 response, after redirecting to `/login`. */
export class UnauthorizedError extends HttpError {
  constructor() {
    super(HTTP_UNAUTHORIZED, 'Unauthorized')
    this.name = 'UnauthorizedError'
  }
}

/** Fetches `${BASE_PATH}${path}` and parses the response as JSON; a 401 redirects to `/login`. */
export async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`${BASE_PATH}${path}`, init)

  if (response.status === HTTP_UNAUTHORIZED) {
    router.push('/login')
    throw new UnauthorizedError()
  }

  if (!response.ok) {
    throw new HttpError(response.status, `Unexpected ${path} response: ${response.status}`)
  }

  return response.json() as Promise<T>
}

/**
 * Use instead of {@link request} when a 403 means the user cannot access
 * the entire page. Redirects to the forbidden page in that case.
 */
export async function requestPageData<T>(path: string): Promise<T> {
  const page = router.currentRoute.value
  try {
    return await request<T>(path)
  } catch (error) {
    if (
      error instanceof HttpError &&
      error.status === HTTP_FORBIDDEN &&
      router.currentRoute.value === page
    ) {
      await router.replace({ name: 'forbidden' })
    }
    throw error
  }
}

/**
 * POSTs [body] as JSON to `${BASE_PATH}${path}`, with any extra [headers], and parses the response as JSON;
 * see {@link request}.
 */
export function postJson<T>(
  path: string,
  body?: unknown,
  headers?: Record<string, string>,
): Promise<T> {
  return request<T>(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', ...headers },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
}
