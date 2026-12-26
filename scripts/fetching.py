"""Reads an https address for the scripts beside this one, with the certificate checked.

Python before 3.13 refuses GitHub's certificates on some Windows computers ("unable to get issuer certificate"):
Windows hands it a certificate in the middle of the chain that it trusts, but not the root above it. Newer versions of
Python accept such a chain, as Windows does; this asks the older ones to do the same. Nothing is left unchecked.
"""
import ssl
import urllib.request

CONTEXT = ssl.create_default_context()
CONTEXT.verify_flags |= ssl.VERIFY_X509_PARTIAL_CHAIN


def fetch(url, timeout=30, agent='LinXTerm build'):
    request = urllib.request.Request(url, headers={'User-Agent': agent})
    with urllib.request.urlopen(request, timeout=timeout, context=CONTEXT) as answer:
        return answer.read()
