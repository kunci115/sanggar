# Guided interface

Approved by the owner on 2026-12-08 from a clickable mockup.

## Why
A newcomer could not tell what the app was for. Everything was shown at once, in Indonesian,
with no emphasis on the next action.

## Goals
- The first screen asks "What do you want to make?" and shows what each tool gives.
- Each tool is a short guided flow: one step a screen, one primary button.
- English everywhere. One HTML file, no outside assets, nothing the content policy blocks.

## Non-goals (for now)
Accounts, a template gallery, a timeline editor, posting to social networks.

## Approaches considered
- A guided steps (chosen): easiest for a first-timer; changing a detail means going back a step.
- B one editor screen: fast for experts, confusing at first.
- C one click then edit: ten minutes of waiting for a result that may be unwanted.

## Tools
| Tool | Steps | Needs |
| --- | --- | --- |
| Product ad | Photos, Scene, Words, Video | exists |
| Anime look | Picture, Style, Result | existing job API (image to image, animate) |
| Image & clip | one screen | exists |
| Story video | Idea, Shots, Video | a server-side runner; later |

## Order
1. Home, look, English, Product ad, Anime look, Image & clip.
2. Own music, logo, brand colour and font, undo, more motion.
3. Story video.
4. Anime from a video, if the VACE test passes.
