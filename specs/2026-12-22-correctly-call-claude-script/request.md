# Request: session-20261222-1812-9e5df42

- source: description

short cut `r` is supposed to open a claude session and start a /jam:review 
so far so good, but I have a script called `claude` that wraps the real `claude` binary. The script does some preparation before calling claude. And it also run it in a VM

when I call `r` from inside jam-board, it by-passed by script. 

And I have a second problem that might be benefit from a potential solution.

I can't make IntelliJ new Air plugin to call my script. I tried many things, including some juggling with symbolic links. 
IntelliJ insist in calling ~/.local/bin/claude, and if we tweak it to call my own script it kind of breaks. 
I suspect that intellij checks if it's a symlink or not 

Anyway, maybe a good solution here is to replace my script by a binary that replaces ~/.local/bin/claude
the origina ~/.local/bin/claude we can rename to ~/.local/bin/claude-orig and the binary will call it instead

so, the idea here is to have a solution that will work for jam board and for intellij
