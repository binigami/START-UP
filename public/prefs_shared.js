/* Shared preferences utilities for Start Up Notch */

// Store and load preferences
const Prefs = {
  storageKey: 'startup_notch_prefs',

  get() {
    try {
      const stored = localStorage.getItem(this.storageKey);
      return stored ? JSON.parse(stored) : {};
    } catch (e) {
      return {};
    }
  },

  set(prefs) {
    try {
      const current = this.get();
      const merged = { ...current, ...prefs };
      localStorage.setItem(this.storageKey, JSON.stringify(merged));
      return merged;
    } catch (e) {
      console.error('Failed to save prefs:', e);
      return null;
    }
  },

  get(key, defaultValue = null) {
    const prefs = this.get();
    return prefs[key] !== undefined ? prefs[key] : defaultValue;
  },

  set(key, value) {
    const prefs = this.get();
    prefs[key] = value;
    return this.set(prefs);
  },

  delete(key) {
    const prefs = this.get();
    delete prefs[key];
    localStorage.setItem(this.storageKey, JSON.stringify(prefs));
  },

  clear() {
    localStorage.removeItem(this.storageKey);
  }
};