# Review an unfinished Studio run

Studio records a small intent before it submits a turn to Codex. If that record is saved but Studio closes or the computer loses power before the outcome is recorded, Studio may show a **Review unfinished run** notice the next time the same account opens the same project.

The notice means Studio has no recorded outcome. Codex may not have received the request, may still have processed it, or may have completed work before the interruption. Studio never resends the turn automatically and never switches accounts because of an unfinished run.

## Review the result

1. Select the same account and project that were active for the run.
2. If the notice offers **Open conversation for review**, open that conversation and inspect its messages.
3. Review the project changes in Studio. If no conversation ID was recorded, check Codex sessions and the project files directly.
4. Only after checking the result, choose **Reviewed; dismiss warning**.

Dismissing the notice records that it was reviewed. It does not claim that the turn succeeded, delete the conversation, or retry the request. If you decide to send the request again, do so manually after checking the conversation and file changes; repeating a request can repeat its side effects.

Recovery entries are limited to the exact account and project scope and contain run metadata, such as the timestamp and any recorded Codex thread or turn IDs. They do not contain the prompt text. A recovery notice is shown only while that account is available and its project scope is ready.
