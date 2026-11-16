# desktop-shell Specification

## Purpose

Provides the native OS GPU-rendered desktop application window for creating or opening local campaigns and executing interactive dice rolls without any WebView dependency.

## Requirements

### Requirement: Launch native desktop window without WebView
The application SHALL start a native GPU-accelerated window on macOS ARM, Windows 11, and Linux without embedding a browser or WebView runtime.

#### Scenario: Starting the desktop application
- **WHEN** the user launches the application binary
- **THEN** a native window opens showing the campaign start controls and ready status

### Requirement: Create or open a campaign from the desktop shell
The application SHALL allow the user to create a new local campaign or open an existing campaign file and display its loaded name and session log.

#### Scenario: Creating a campaign in the UI
- **WHEN** the user enters a campaign name, selects a destination path, and confirms creation
- **THEN** the application creates the campaign database and displays the active campaign workspace

### Requirement: Submit dice rolls and record them in the session log
The application SHALL allow the user to enter a dice expression in an open campaign, view individual rolled dice and totals immediately, and persist the roll to the campaign log.

#### Scenario: Rolling dice from the session panel
- **WHEN** the user enters `2d20kh1+5` in the active campaign dice input and triggers a roll
- **THEN** the application appends the evaluated roll breakdown and total to the visible session log and saves it locally

### Requirement: Display battlemap canvas alongside session side panel
When a campaign is open, the application SHALL display the interactive battlemap canvas and scene/token toolbar in the main workspace alongside the dice roller and session log side panel.

#### Scenario: Opening a campaign displays the tabletop workspace
- **WHEN** the user creates or opens a campaign in the desktop application
- **THEN** the central area renders the active scene battlemap canvas with toolbar controls while the side panel keeps the dice roller and session log accessible
