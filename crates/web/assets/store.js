export const store = {
  state: undefined,
  token: sessionStorage.getItem("access"),
  tab: "Play",
  reversed: false,
  revision: undefined,
  playedAt: 0,
  collection: undefined,
  gameFolder: "games",
};

export const hooks = {
  refreshGuide: undefined,
  exitReview: undefined,
  exitTrial: undefined,
  leaveEditor: undefined,
};

export function stored(name) {
  try {
    return JSON.parse(localStorage.getItem("femto." + name)) || {};
  } catch {
    return {};
  }
}

export function save(name, value) {
  localStorage.setItem("femto." + name, JSON.stringify(value));
}
