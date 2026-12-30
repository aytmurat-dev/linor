/** A rule covers the site itself and everything under it. */
export const covers = (rule: string, host: string): boolean => host === rule || host.endsWith(`.${rule}`);
