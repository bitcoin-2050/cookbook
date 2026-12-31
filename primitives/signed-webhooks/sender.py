"""Sends a signed message to signed-webhooks, from a server in Python. Nothing to install.

    python3 sender.py <secret> <message> <address>
"""
import base64
import hashlib
import hmac
import secrets
import sys
import time
import urllib.request


def headers_for(body: bytes, secret: str) -> dict[str, str]:
    """The three headers to send with these bytes. Send these bytes, and not a JSON written again."""
    number, now = f"msg_{secrets.token_hex(16)}", str(int(time.time()))
    key = base64.b64decode(secret.removeprefix("whsec_"))
    signature = hmac.new(key, f"{number}.{now}.".encode() + body, hashlib.sha256).digest()
    return {
        "webhook-id": number,
        "webhook-timestamp": now,
        "webhook-signature": "v1," + base64.b64encode(signature).decode(),
    }


if __name__ == "__main__":
    secret_file, message_file, address = sys.argv[1:]
    with open(secret_file) as file:
        shared_secret = file.readline().strip()
    with open(message_file, "rb") as file:
        message = file.read()
    request = urllib.request.Request(address, message, headers_for(message, shared_secret))
    print(urllib.request.urlopen(request, timeout=10).read().decode(), end="")
