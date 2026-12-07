/** Identify a merge request by its URL route, including self-hosted GitLab. */
export function requestForge(url: string): "GitHub" | "GitLab" {
  try {
    const { pathname } = new URL(url);
    return /\/-\/merge_requests\/\d+\/?$/.test(pathname) ? "GitLab" : "GitHub";
  } catch {
    return "GitHub";
  }
}
