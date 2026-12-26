package com.theggsrepo.rustycache;

// Interface of the helper process Shizuku starts on our behalf (running as
// the shell user, i.e. with ADB-level privileges).
interface IUserService {
    // Runs `command` with /system/bin/sh and returns "EXIT:<code>\n<output>".
    String runCommand(String command);
}
