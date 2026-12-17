# START-UP Project Structure – Frontend & Backend Responsibilities

We are developing START-UP using **Rust + Tauri 2 + React + TypeScript**.

The project is divided into two main parts: Frontend and Backend.

## 1. FRONTEND DEVELOPER

**Work inside: `src/`**

The frontend developer is responsible for everything related to the user interface, design, animations, interactions, and visual experience.

Main folders:

- `src/app/` – Main application setup, routing, and providers.
- `src/components/` – Reusable UI components, buttons, dialogs, and widgets.
- `src/features/` – Individual application features.
- `src/features/notch/` – Notch UI, expanded/compact views, components, and animations.
- `src/features/dock/` – Dock interface.
- `src/features/clipboard/` – Clipboard interface.
- `src/features/file-tools/` – File tools interface.
- `src/features/screen-tools/` – Screen tools interface.
- `src/features/ocr/` – OCR interface.
- `src/features/audio/` – Audio interface.
- `src/features/media/` – Media interface.
- `src/features/notes/` – Notes interface.
- `src/features/focus/` – Focus interface.
- `src/features/settings/` – Settings interface.
- `src/hooks/` – Reusable React hooks.
- `src/services/` – Frontend communication with the Rust backend.
- `src/stores/` – Frontend state management using Zustand.
- `src/types/` – TypeScript types.
- `src/styles/` – Global CSS, variables, and themes.
- `src/assets/` – Frontend images, icons, and other assets.

**Frontend responsibilities:**
- UI design and implementation.
- Responsive layouts.
- Notch animations and transitions.
- User interactions.
- Component development.
- Frontend state management.
- Connecting the UI to backend commands through Tauri IPC.

## 2. BACKEND DEVELOPER

**Work inside: `src-tauri/src/`**

The backend developer is responsible for Rust logic, operating-system integration, system operations, and application functionality.

Main folders:

- `src-tauri/src/commands/` – Tauri commands called by the frontend.
- `src-tauri/src/core/` – Application state, event bus, errors, and configuration.
- `src-tauri/src/features/` – Backend logic for individual application features.
- `src-tauri/src/features/notch/` – Notch controller, positioning, and behavior.
- `src-tauri/src/services/` – Shared backend services.
- `src-tauri/src/services/window_manager/` – Floating windows, monitor detection, and window positioning.
- `src-tauri/src/services/database/` – Database operations.
- `src-tauri/src/services/file_system/` – File-system operations.
- `src-tauri/src/services/notifications/` – Desktop notifications.
- `src-tauri/src/services/shortcuts/` – Global keyboard shortcuts.
- `src-tauri/src/platform/windows/` – Windows-specific native functionality.
- `src-tauri/src/platform/macos/` – macOS-specific native functionality.
- `src-tauri/src/security/` – Permissions and path validation.

**Backend responsibilities:**
- Rust business logic.
- Tauri commands and events.
- Native Windows and macOS integrations.
- Transparent and always-on-top floating windows.
- Monitor detection and positioning.
- Clipboard and file-system operations.
- Audio and media system integration.
- Global shortcuts.
- Database and background tasks.
- Security and permission handling.

## 3. SHARED TAURI CONFIGURATION

**Work inside: `src-tauri/` (outside `src/`)**

This folder contains the Tauri project configuration and build-related files:

- `Cargo.toml`
- `build.rs`
- `tauri.conf.json`
- `capabilities/`
- `icons/`

Changes affecting Tauri configuration, permissions, capabilities, or application packaging should be coordinated between frontend and backend developers.

## 4. HOW FRONTEND AND BACKEND WILL COMMUNICATE

The frontend and backend must communicate through Tauri commands and events.

Example workflow:

1. User clicks a button in the React frontend.
2. Frontend calls a Rust command using Tauri IPC.
3. Rust backend performs the requested system operation.
4. Backend returns the result or emits an event.
5. React frontend updates the UI.

## 5. IMPORTANT TEAM RULES

- Frontend developer should mainly work inside `src/`.
- Backend developer should mainly work inside `src-tauri/src/`.
- Do not modify another developer's files without coordination.
- Agree on command names, arguments, return types, and events before integration.
- Keep frontend UI separate from backend system logic.
- Platform-specific code must remain inside the appropriate Windows or macOS folders.
- Use Git branches and pull requests to merge changes.
- Do not copy or reuse code from the previous Python/PySide6 project. This is a completely fresh implementation.

**Main principle:**

`src/` = What the user sees and interacts with.

`src-tauri/src/` = How the application works behind the scenes and interacts with the operating system.

Both developers must coordinate to integrate their work into one working START-UP desktop application.