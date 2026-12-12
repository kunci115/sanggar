[Back to the README](../README.md)

# Older examples: a story from one sentence

These three films were made with the painted **Story** look (Z-Image Turbo pictures, Wan 2.2 motion). For the newer comic and realistic looks, and a side by side comparison, see the [README](../README.md#what-it-makes-and-how-good-it-is).

## Example: one sentence, one film

**The input** was one sentence, typed into the Story page with the *Ink cartoon* look, upright, 480p:

> A tiny mouse wakes a huge lion, gets caught, begs for mercy, and years later gnaws through the ropes
> of a hunter's net to save the lion's life.

**The output** is an 18 second vertical film (480x832): 8 scenes written by the local agent, painted,
animated, narrated in English with yellow captions, and ended with a closing card. It passes
[the film check](GUIDE.md#story-video) (8 cuts, -16.2 LUFS, nothing flagged).

| One sentence in | The film |
| --- | --- |
| *the sentence above* | ![A lion and a mouse in an ink cartoon look](media/lion-mouse-ink.gif) |
| | First 9 seconds, silent. [Watch the whole film with sound](media/lion-mouse-ink.mp4) |

**What was automatic, what was not**

- Automatic: the 8 scenes and their narration, every picture, every clip, the voice, captions, joining,
  the film check. The closing card text was typed by hand.
- By hand: pictures 4 to 8 were drawn again with a lower *how different* setting, because the first try
  put a person into scenes that had only animals. That is a known weakness, see [Limits](GUIDE.md#limits).
- Time: about 35 minutes on the M5 (pictures about 1 minute each, clips about 3 minutes each).
- Rough edges you can see: the lion's face changes a little from scene to scene, and the hunter is never
  shown, only his net.

## Example: the same, in Indonesian, fully automatic

One sentence in Indonesian, typed into the **API** by a script that did nothing else (no edits, no
redraws): the agent wrote 9 scenes, every picture, clip, voice line, caption and the closing card
came from the studio. The text under each picture is English because the painter understands it;
the narration is Indonesian.

> Seekor kancil cerdik menipu buaya-buaya untuk menyeberangi sungai dengan berjalan di punggung mereka.

| First 9 seconds, silent | |
| --- | --- |
| ![A mouse-deer and crocodiles in an ink cartoon look](media/kancil-buaya.gif) | [Watch the whole 20 s film with sound](media/kancil-buaya.mp4) |

**Honest notes.** It took three tries: the first two had giant girls' faces in most scenes, until we
found the cause (the look and the agent's own wording asked for faces and human features) and removed it.
The kancil is drawn as a rodent-like animal: the painter does not know the word, only what the agent
describes. Characters change a little from scene to scene. The film check finds no fault (-15.5 LUFS),
which is not a verdict on the story.

## Example: one ride, drawn two ways

**The input** was 15 lines of text, one per scene, written by hand. The first four:

> 1. Late afternoon, pulling out of a building ramp onto a wide empty avenue.
> 2. Late afternoon golden light, a wide avenue lined with glass towers.
> 3. Golden hour, very tall towers rising close on both sides of the road.
> 4. Golden hour, a pedestrian footbridge crossing over the road ahead.

and so on through sunset, a red light, a bus overtaken, a flyover, and night at a coffee stall,
plus one sentence kept in every picture ("first-person view from a motorcycle rider, black handlebars").

**The output** is a 27 second vertical film (480x832) with an Indonesian voice-over. The same 15 lines
were run twice, only the *look* changed. Nothing was filmed and no stock footage was used.

| Look: realistic | Look: anime |
| --- | --- |
| ![Realistic ride through a city](media/ride-realistic.gif) | ![The same story drawn as anime](media/ride-anime.gif) |
| [Watch with sound](media/ride-realistic.mp4) | [Watch with sound](media/ride-anime.mp4) |

The GIFs are silent highlights; the MP4 links have the voice. Both were made on one Apple M5 with
16 GB, in about 40 minutes of generation each, plus the scenes that had to be redone.

| Step | Model | Time each |
| --- | --- | --- |
| 15 scenes drawn at 480x832 | Z-Image Turbo | about 50 s |
| Each scene set in motion, 2 s | Wan 2.2 TI2V 5B | 90 to 120 s |
| Narration, 7 lines in one cloned voice | VoxCPM2 8-bit | 10 to 35 s a line |
| Joined with short cross-fades | ffmpeg | seconds |

**What was automatic, what was not**

- Automatic: drawing, motion, voice, joining. **Not automatic here:** the 15 lines and the voice lines
  were written by a person, and this pair was driven by a script against the [HTTP API](GUIDE.md#http-api).
  The newer **Story** page can also have the agent write the scenes from one sentence; it is
  [newer and has fewer hours behind it](GUIDE.md#limits).
- Every scene starts from one anchor picture, which keeps the motorcycle consistent. It still
  changes a little between shots.
- Models invent things: a bus drawn facing the camera seemed to reverse, and an extra rider
  appeared in most anime scenes until the prompt said the road was empty. Look at the stills
  before spending time on motion.
- In the realistic version the last scenes were meant to be night and are not.
- Redrawing an existing video as anime (edge-guided Wan VACE) looked like a filter, not like
  anime. The anime version here is drawn from words, so its motion differs from the realistic one.

